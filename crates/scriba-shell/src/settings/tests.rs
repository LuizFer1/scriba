use super::*;

fn sample() -> Settings {
    let mut settings = Settings::default();
    settings.appearance.theme = ThemeChoice::Dark;
    settings.appearance.accent = Some("#00bc7d".into());
    settings.appearance.language = LanguageChoice::PtBr;
    settings.editor.text_font = Some("Georgia".into());
    settings.editor.font_size = 17.0;
    settings.autosave = false;
    settings.recent_vaults = vec![PathBuf::from("/notas/ção")];
    settings.last_vault = Some(PathBuf::from("/notas/ção"));
    settings.standalone_folders = vec![PathBuf::from("/obsidian/ção")];
    settings.sessions.insert(
        "/notas/ção".into(),
        VaultSession {
            panes: vec![PaneSession {
                tabs: vec!["a.md".into(), "pasta/á.md".into()],
                active: 1,
                pinned: vec!["a.md".into()],
                history: vec![
                    HistoryEntry {
                        path: "a.md".into(),
                        cursor: 4,
                    },
                    HistoryEntry {
                        path: "pasta/á.md".into(),
                        cursor: 0,
                    },
                ],
                history_at: 1,
            }],
            active_pane: 0,
            expanded: vec!["pasta".into()],
            ..VaultSession::default()
        },
    );
    settings.window = Some(WindowRect {
        x: 10.0,
        y: 20.0,
        width: 1000.0,
        height: 700.0,
        maximized: true,
    });
    settings
        .keybindings
        .insert("note.new".into(), "ctrl-alt-n".into());
    settings.run_in_background = true;
    settings.start_with_system = true;
    settings
}

#[test]
fn saved_settings_load_back_equal() {
    let dir = tempfile::tempdir().unwrap();
    let settings = sample();
    settings.save(dir.path()).unwrap();
    assert_eq!(Settings::load(dir.path()), settings);
    // Nenhum temporário sobra.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_session_without_pinned_tabs_loads_with_an_empty_list() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(FILE_NAME),
        r#"{"sessions":{"/v":{"panes":[{"tabs":["a.md"],"active":0}]}}}"#,
    )
    .unwrap();
    let loaded = Settings::load(dir.path());
    assert!(loaded.sessions["/v"].panes[0].pinned.is_empty());
}

#[test]
fn a_session_without_history_still_loads() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(FILE_NAME),
        r#"{"sessions":{"/v":{"panes":[{"tabs":["a.md"],"active":0}]}}}"#,
    )
    .unwrap();
    let pane = &Settings::load(dir.path()).sessions["/v"].panes[0];
    assert_eq!(pane.tabs, ["a.md"]);
    assert!(pane.history.is_empty());
    assert_eq!(pane.history_at, 0);
}

#[test]
fn a_missing_file_means_defaults_with_autosave_on() {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings::load(dir.path());
    let fresh = Settings {
        choose_plugins: true,
        ..Settings::default()
    };
    assert_eq!(settings, fresh);
    assert!(settings.autosave);
    assert!(!settings.start_with_system);
}

#[test]
fn the_choice_of_plugins_stays_open_after_saving() {
    let dir = tempfile::tempdir().unwrap();
    let mut settings = Settings::load(dir.path());
    settings.remember_vault(Path::new("/notas"), 1);
    settings.save(dir.path()).unwrap();
    assert!(Settings::load(dir.path()).choose_plugins);
}

#[test]
fn a_file_that_cannot_be_read_asks_nothing() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(FILE_NAME)).unwrap();
    assert!(!Settings::load(dir.path()).choose_plugins);
}

#[test]
fn a_file_from_0_2_1_asks_nothing_and_keeps_its_keys() {
    let written = include_str!("fixtures/settings-0.2.1.json");
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(FILE_NAME), written).unwrap();
    let settings = Settings::load(dir.path());
    assert!(!settings.choose_plugins);
    // Sem escolha gravada, todo plugin vale ligado.
    assert!(settings.plugins.is_empty());
    settings.save(dir.path()).unwrap();
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap())
            .unwrap();
    let written: Map<String, Value> = serde_json::from_str(written).unwrap();
    for (key, value) in &written {
        assert_eq!(saved.get(key), Some(value), "{key}");
    }
    assert_eq!(saved.get("choose_plugins"), None);
}

#[test]
fn unknown_keys_survive_a_load_and_save() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(FILE_NAME),
        r#"{"future":{"x":1},"appearance":{"theme":"light","glow":2},"editor":{"ruler":80}}"#,
    )
    .unwrap();
    let settings = Settings::load(dir.path());
    assert_eq!(settings.appearance.theme, ThemeChoice::Light);
    assert_eq!(
        settings.editor.font_size,
        EditorAppearance::default().font_size
    );
    settings.save(dir.path()).unwrap();
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap())
            .unwrap();
    assert_eq!(saved["future"]["x"], 1);
    assert_eq!(saved["appearance"]["glow"], 2);
    assert_eq!(saved["editor"]["ruler"], 80);
}

#[test]
fn hover_preview_defaults_to_true_when_absent() {
    assert!(EditorAppearance::default().hover_preview);
    let editor: EditorAppearance = serde_json::from_str("{}").unwrap();
    assert!(editor.hover_preview);
}

#[test]
fn a_wrongly_typed_hover_preview_keeps_the_rest_of_the_editor() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(FILE_NAME),
        r#"{"editor":{"hover_preview":"x","font_size":18,"ruler":80}}"#,
    )
    .unwrap();
    let settings = Settings::load(dir.path());
    assert!(settings.editor.hover_preview);
    assert_eq!(settings.editor.font_size, 18.0);
    settings.save(dir.path()).unwrap();
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap())
            .unwrap();
    assert_eq!(saved["editor"]["ruler"], 80);
    assert_eq!(saved["editor"]["hover_preview"], true);
}

#[test]
fn a_corrupt_file_is_backed_up_and_replaced_by_defaults() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(FILE_NAME), "{ \"autosave\": fal").unwrap();
    assert_eq!(Settings::load(dir.path()), Settings::default());
    let backup = std::fs::read_to_string(dir.path().join("settings.json.bak")).unwrap();
    assert_eq!(backup, "{ \"autosave\": fal");
}

#[test]
fn a_wrongly_typed_value_only_resets_its_own_section() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(FILE_NAME),
        r#"{"editor":"big","autosave":"yes","appearance":{"theme":"dark"}}"#,
    )
    .unwrap();
    let settings = Settings::load(dir.path());
    assert_eq!(settings.editor, EditorAppearance::default());
    assert!(settings.autosave);
    assert_eq!(settings.appearance.theme, ThemeChoice::Dark);
    assert!(!dir.path().join("settings.json.bak").exists());
}

#[test]
fn a_wrongly_typed_plugin_choice_keeps_the_rest_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let load = |json: &str| {
        std::fs::write(dir.path().join(FILE_NAME), json).unwrap();
        Settings::load(dir.path())
    };
    let loaded = load(r#"{"autosave":false,"plugins":{"search":"no","tags":false}}"#);
    assert!(!loaded.autosave);
    assert_eq!(loaded.plugins, BTreeMap::from([("tags".to_owned(), false)]));
    let loaded = load(r#"{"autosave":false,"plugins":5}"#);
    assert!(!loaded.autosave);
    assert!(loaded.plugins.is_empty());
    assert!(!dir.path().join(format!("{FILE_NAME}.bak")).exists());
}

#[test]
fn out_of_range_numbers_are_clamped() {
    let mut settings = Settings::default();
    settings.editor.font_size = 400.0;
    settings.editor.line_height = 0.0;
    settings.editor.max_line_width = f32::NAN;
    settings.sanitize();
    assert_eq!(settings.editor.font_size, *FONT_SIZE_RANGE.end());
    assert_eq!(settings.editor.line_height, *LINE_HEIGHT_RANGE.start());
    assert_eq!(
        settings.editor.max_line_width,
        EditorAppearance::default().max_line_width
    );
}

#[test]
fn recent_vaults_keep_the_newest_first_without_repeats() {
    let mut settings = Settings::default();
    for index in 0..MAX_RECENT_VAULTS + 3 {
        settings.remember_vault(Path::new(&format!("/v{index}")), index as i64);
    }
    settings.remember_vault(Path::new("/v5"), 100);
    assert_eq!(settings.recent_vaults.len(), MAX_RECENT_VAULTS);
    assert_eq!(settings.recent_vaults[0], PathBuf::from("/v5"));
    assert_eq!(settings.last_vault, Some(PathBuf::from("/v5")));
    // A hora acompanha só os recentes.
    assert_eq!(settings.vault_opened(Path::new("/v5")), Some(100));
    assert_eq!(settings.vault_opened(Path::new("/v0")), None);
    assert_eq!(settings.vaults_opened.len(), MAX_RECENT_VAULTS);
    settings.forget_vault(Path::new("/v5"));
    assert!(!settings.recent_vaults.contains(&PathBuf::from("/v5")));
    assert_eq!(settings.vault_opened(Path::new("/v5")), None);
    assert_eq!(settings.last_vault, None);
}

#[test]
fn config_dir_follows_the_platform_convention() {
    let env = |pairs: &'static [(&str, &str)]| {
        move |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        }
    };
    assert_eq!(
        config_dir_from(true, env(&[("APPDATA", "C:/r")])),
        Some(PathBuf::from("C:/r").join("Scriba"))
    );
    assert_eq!(
        config_dir_from(false, env(&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")])),
        Some(PathBuf::from("/x").join("scriba"))
    );
    assert_eq!(
        config_dir_from(false, env(&[("XDG_CONFIG_HOME", ""), ("HOME", "/h")])),
        Some(PathBuf::from("/h").join(".config").join("scriba"))
    );
    assert_eq!(
        config_dir_from(true, env(&[(CONFIG_DIR_VAR, "/o"), ("APPDATA", "C:/r")])),
        Some(PathBuf::from("/o"))
    );
    assert_eq!(config_dir_from(true, env(&[])), None);
}

#[test]
fn zoom_is_clamped_and_rounded_to_a_tenth() {
    for (given, expected) in [
        (0.1, 0.5),
        (3.0, 2.0),
        (1.04, 1.0),
        (1.26, 1.3),
        (f32::NAN, 1.0),
    ] {
        let mut settings = Settings::default();
        settings.appearance.zoom = given;
        settings.sanitize();
        assert_eq!(settings.appearance.zoom, expected, "{given}");
    }
}

#[test]
fn an_old_file_without_zoom_loads_at_100_percent() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(FILE_NAME),
        r#"{"appearance":{"theme":"dark","zoom":"big"}}"#,
    )
    .unwrap();
    let appearance = Settings::load(dir.path()).appearance;
    assert_eq!(appearance.theme, ThemeChoice::Dark);
    assert_eq!(appearance.zoom, 1.0);
    assert_eq!(appearance.ui_font_size, crate::theme::UI_FONT_SIZE);
    assert_eq!(appearance.ui_font, None);
}

fn session(json: &str) -> VaultSession {
    serde_json::from_str(json).unwrap()
}

#[test]
fn a_session_without_folds_still_loads() {
    let session = session(r#"{"panes":[{"tabs":["a.md"]}]}"#);
    assert_eq!(session.panes[0].tabs, ["a.md"]);
    assert_eq!(session.folds, FoldedNotes::default());
}

#[test]
fn folds_of_the_wrong_type_keep_the_tabs() {
    for folds in ["5", r#""x""#, "[1]", r#"{"a.md":"x","b.md":[3]}"#] {
        let session = session(&format!(
            r#"{{"panes":[{{"tabs":["a.md"]}}],"folds":{folds}}}"#
        ));
        assert_eq!(session.panes[0].tabs, ["a.md"]);
        assert!(session.folds.get("a.md").is_empty());
    }
    let session = session(r#"{"folds":{"a.md":"x","b.md":[3]}}"#);
    assert_eq!(session.folds.get("b.md"), [3]);
}

#[test]
fn folds_keep_their_order_and_unknown_keys_survive() {
    let json = r#"{"future":1,"folds":{"z.md":[1],"a.md":[2,5],"m.md":[0]}}"#;
    let saved = serde_json::to_string(&session(json)).unwrap();
    assert!(saved.contains(r#""folds":{"z.md":[1],"a.md":[2,5],"m.md":[0]}"#));
    assert!(saved.contains(r#""future":1"#));
}

#[test]
fn only_the_most_recent_notes_keep_their_folds() {
    let mut folds = FoldedNotes::default();
    for note in 0..=MAX_FOLDED_NOTES {
        folds.remember(&format!("{note}.md"), vec![1]);
    }
    assert!(folds.get("0.md").is_empty());
    assert_eq!(folds.get("1.md"), [1]);
    // Dobrar de novo a mais antiga a torna a mais recente.
    folds.remember("1.md", vec![2]);
    folds.remember("novo.md", vec![1]);
    assert_eq!(folds.get("1.md"), [2]);
    assert!(folds.get("2.md").is_empty());
}

#[test]
fn folds_follow_a_rename_and_go_with_a_delete() {
    let mut folds = FoldedNotes::default();
    folds.remember("p/a.md", vec![1]);
    folds.remember("b.md", vec![2]);
    folds.retarget("p", Some("q"));
    assert_eq!(folds.get("q/a.md"), [1]);
    folds.retarget("b.md", None);
    assert!(folds.get("b.md").is_empty());
}

#[test]
fn the_editor_options_default_when_the_keys_are_missing() {
    let editor: EditorAppearance = serde_json::from_str("{}").unwrap();
    assert!(!editor.line_numbers && editor.auto_pair && editor.inline_title);
    assert_eq!(editor.indent_with, IndentWith::Tab);
    assert_eq!(editor.indent_size, 4);
    assert_eq!(editor.default_mode, DefaultMode::Live);
    assert_eq!(editor.properties, PropertiesView::Visible);
}

#[test]
fn wrongly_typed_editor_options_fall_back_without_losing_the_rest() {
    let editor: EditorAppearance = serde_json::from_str(
        r#"{"line_numbers":"x","auto_pair":3,"inline_title":"x","indent_with":"tabs","indent_size":"a",
            "default_mode":7,"properties":"nope","font_size":20,"ruler":80}"#,
    )
    .unwrap();
    assert_eq!(editor.indent_with, IndentWith::Tab);
    assert_eq!(editor.indent_size, 4);
    assert!(editor.auto_pair && !editor.line_numbers && editor.inline_title);
    assert_eq!(editor.default_mode, DefaultMode::Live);
    assert_eq!(editor.properties, PropertiesView::Visible);
    assert_eq!(editor.font_size, 20.0);
    assert_eq!(editor.unknown["ruler"], 80);
}

#[test]
fn the_indent_size_is_clamped() {
    for (written, expected) in [(0, 1), (-1, 1), (3, 3), (99, 8)] {
        let mut settings: Settings =
            serde_json::from_str(&format!(r#"{{"editor":{{"indent_size":{written}}}}}"#)).unwrap();
        settings.sanitize();
        assert_eq!(settings.editor.indent_size, expected);
    }
}

#[test]
fn old_settings_load_with_an_empty_palette() {
    let settings: Settings = serde_json::from_str(r#"{"autosave":false}"#).unwrap();
    assert_eq!(settings.palette, PaletteMemory::default());
}

#[test]
fn an_old_session_opens_with_the_left_sidebar() {
    let old = session(r#"{"panes":[{"tabs":["a.md"]}]}"#);
    assert!(old.left_open && old.right_open.is_none());
    assert_eq!(old.left_view, "files");
    assert_eq!(old.right_view, None);
    assert!(session(r#"{"left_open":5}"#).left_open);
}

#[test]
fn sidebars_round_trip_with_unknown_keys() {
    let json = r#"{"future":1,"left_open":false,"right_open":true,"left_view":"search","right_view":"outline"}"#;
    let loaded = session(json);
    assert!(!loaded.left_open && loaded.right_open == Some(true));
    let saved = serde_json::to_string(&loaded).unwrap();
    assert!(saved.contains(r#""future":1"#));
    assert_eq!(session(&saved), loaded);
}

#[test]
fn export_defaults_and_round_trip() {
    let defaults = ExportSettings::default();
    assert_eq!(defaults.paper, PaperChoice::A4);
    assert_eq!(defaults.margin_mm, 20);
    assert!(defaults.title && defaults.page_numbers && !defaults.include_frontmatter);
    let mut settings = Settings::default();
    settings.export.paper = PaperChoice::Letter;
    settings.export.margin_mm = 12;
    settings.export.include_frontmatter = true;
    let json = serde_json::to_string(&settings).unwrap();
    assert!(json.contains("\"page_numbers\""));
    assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
}

#[test]
fn export_bad_field_falls_back_alone() {
    let json = r#"{"autosave":false,"export":{"paper":"letter","margin_mm":"x","title":3,"page_numbers":false,"extra":1}}"#;
    let settings: Settings = serde_json::from_str(json).unwrap();
    assert!(!settings.autosave);
    assert_eq!(settings.export.paper, PaperChoice::A4);
    assert_eq!(settings.export.margin_mm, 20);
    assert!(settings.export.title);
    assert!(!settings.export.page_numbers);
    assert_eq!(settings.export.unknown["extra"], 1);
    let wrong: Settings = serde_json::from_str(r#"{"export":5,"autosave":false}"#).unwrap();
    assert_eq!(wrong.export, ExportSettings::default());
    assert!(!wrong.autosave);
}

#[test]
fn export_margin_is_clamped_and_converts() {
    let mut settings: Settings = serde_json::from_str(r#"{"export":{"margin_mm":900}}"#).unwrap();
    settings.sanitize();
    assert_eq!(settings.export.margin_mm, 50);
    settings.export.margin_mm = 1;
    settings.sanitize();
    assert_eq!(settings.export.margin_mm, 5);
}

#[test]
fn agent_access_loses_only_the_invalid_entry_and_defaults_to_off() {
    let dir = tempfile::tempdir().unwrap();
    let vault = tempfile::tempdir().unwrap();
    let key = scriba_core::vault::vault_key(vault.path()).unwrap();
    let json = serde_json::json!({
        "agent_access": { key.clone(): "write", "/outro": "tudo" },
        "futuro": 1,
    });
    std::fs::write(dir.path().join(FILE_NAME), json.to_string()).unwrap();
    let settings = Settings::read(dir.path());
    assert_eq!(settings.agent_access.len(), 1);
    assert_eq!(settings.access_for(vault.path()), AgentAccess::Write);
    assert_eq!(settings.access_for(dir.path()), AgentAccess::Off);
    assert!(settings.unknown.contains_key("futuro"));
    assert!(!dir.path().join("settings.json.bak").exists());
}

#[test]
fn set_access_round_trips() {
    let vault = tempfile::tempdir().unwrap();
    let mut settings = Settings::default();
    settings.set_access(vault.path(), AgentAccess::Read);
    assert_eq!(settings.access_for(vault.path()), AgentAccess::Read);
}

#[test]
fn a_bad_standalone_folders_value_falls_back_to_empty() {
    let settings: Settings = serde_json::from_str(r#"{"standalone_folders": 3}"#).unwrap();
    assert!(settings.standalone_folders.is_empty());
}

#[test]
fn a_sound_device_that_cannot_be_read_goes_back_to_the_system_one() {
    let read = |json: &str| Settings::parse(json.as_bytes()).unwrap().audio;
    let pinned = |device: &str| format!(r#"{{"audio":{{"speed":1.5,{device}}}}}"#);
    let audio = read(&pinned(r#""output":{"id":"wasapi:a","name":"Fone"}"#));
    let output = audio.output.clone().unwrap();
    assert_eq!(
        (output.id.as_str(), output.name.as_str()),
        ("wasapi:a", "Fone")
    );
    assert_eq!(audio.microphone, None);
    let saved = serde_json::to_value(&audio).unwrap();
    assert_eq!(saved["output"]["id"], "wasapi:a");

    for broken in ["3", "null", r#""Fone""#, r#"{"id":"wasapi:a"}"#] {
        for key in ["output", "microphone"] {
            let audio = read(&pinned(&format!(r#""{key}":{broken}"#)));
            assert_eq!((audio.output, audio.microphone), (None, None), "{broken}");
            assert_eq!(audio.speed, 1.5, "o resto fica");
        }
    }
    let default = serde_json::to_value(read("{}")).unwrap();
    assert!(default.get("output").is_none());
}

#[test]
fn the_audio_speed_stays_in_range() {
    let read = |json: &str| Settings::parse(json.as_bytes()).unwrap().audio.speed;
    assert_eq!(read(r#"{}"#), 1.0);
    assert_eq!(read(r#"{"audio":{"speed":1.5}}"#), 1.5);
    assert_eq!(read(r#"{"audio":{"speed":9}}"#), 2.0);
    assert_eq!(read(r#"{"audio":{"speed":"x"}}"#), 1.0);
}

#[test]
fn the_transcription_choices_keep_what_this_version_does_not_know() {
    let read = |json: &str| Settings::parse(json.as_bytes()).unwrap().audio;
    let json =
        r#"{"audio":{"transcription":{"model":"huge","language":"xx","clean":true,"new":1}}}"#;
    let audio = read(json);
    assert_eq!(audio.transcription.model.as_deref(), Some("huge"));
    assert!(audio.transcription.clean);
    let saved = serde_json::to_value(&audio).unwrap();
    let wanted: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(saved["transcription"], wanted["audio"]["transcription"]);

    let broken = read(r#"{"audio":{"speed":1.5,"transcription":{"model":3,"clean":"x"}}}"#);
    assert_eq!(broken.transcription, Transcription::default());
    assert_eq!(broken.speed, 1.5);
    let saved = serde_json::to_value(&broken).unwrap();
    assert!(saved.get("transcription").is_none());
}
