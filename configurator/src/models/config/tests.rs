use crate::models::KeybindingField;
use crate::{test_env, test_temp};

use wayscriber::config::{
    BoardGridConfig, BoardGridKindConfig, BoardsConfig, RegionPicker, ToolbarRebindModifier,
    TrayIconStyle,
};
use wayscriber::domain::BoardGridKind;
use wayscriber::draw::ArrowStyle;
use wayscriber::input::DragBindableTool;
use wayscriber::{config, domain, i18n};

use std::fs;

use super::super::color::ColorInput;

#[test]
fn laser_settings_round_trip_and_reject_out_of_range_drafts() {
    let mut config = Config::default();
    config.laser.color = [0.0, 0.5, 1.0, 0.75];
    config.laser.width = 8.0;
    config.laser.hold_ms = 2000;
    config.laser.fade_ms = 250;
    let mut draft = ConfigDraft::from_config(&config);
    assert_eq!(draft.laser_width, "8");
    assert_eq!(draft.laser_hold_ms, "2000");
    assert_eq!(draft.laser_fade_ms, "250");

    draft.laser_width = "12".to_string();
    draft.laser_hold_ms = "0".to_string();
    draft.set_quad(QuadField::LaserColor, 0, "1".to_string());
    let saved = draft.to_config(&config).expect("valid laser draft");
    assert_eq!(saved.laser.width, 12.0);
    assert_eq!(saved.laser.hold_ms, 0);
    assert_eq!(saved.laser.fade_ms, 250);
    assert_eq!(saved.laser.color, [1.0, 0.5, 1.0, 0.75]);

    for (width, hold, fade) in [("1", "0", "0"), ("8", "40000", "0"), ("8", "0", "9000")] {
        draft.laser_width = width.to_string();
        draft.laser_hold_ms = hold.to_string();
        draft.laser_fade_ms = fade.to_string();
        assert!(
            draft.to_config(&config).is_err(),
            "width {width}, hold {hold}, fade {fade} must be refused"
        );
    }
}

#[test]
fn shape_pen_sensitivity_round_trips_and_rejects_invalid_drafts() {
    let mut config = Config::default();
    config.drawing.shape_recognition_sensitivity = 3;
    let mut draft = ConfigDraft::from_config(&config);
    assert_eq!(draft.drawing_shape_recognition_sensitivity, "3");

    draft.drawing_shape_recognition_sensitivity = "4".to_string();
    assert_eq!(
        draft
            .to_config(&config)
            .expect("valid sensitivity")
            .drawing
            .shape_recognition_sensitivity,
        4
    );

    draft.drawing_shape_recognition_sensitivity = "5".to_string();
    assert!(draft.to_config(&config).is_err());
    assert_eq!(draft.drawing_shape_recognition_sensitivity, "5");
}

#[test]
fn share_tool_color_round_trips() {
    let mut config = Config::default();
    assert!(!config.drawing.share_tool_color);
    config.drawing.share_tool_color = true;

    let mut draft = ConfigDraft::from_config(&config);
    assert!(draft.drawing_share_tool_color);

    draft.set_toggle(ToggleField::DrawingShareToolColor, false);
    assert!(
        !draft
            .to_config(&config)
            .expect("valid draft")
            .drawing
            .share_tool_color
    );

    draft.set_toggle(ToggleField::DrawingShareToolColor, true);
    assert!(
        draft
            .to_config(&config)
            .expect("valid draft")
            .drawing
            .share_tool_color
    );
}

#[test]
fn shape_pen_grid_snap_round_trips() {
    let mut config = Config::default();
    assert!(config.drawing.shape_recognition_grid_snap);
    config.drawing.shape_recognition_grid_snap = false;

    let mut draft = ConfigDraft::from_config(&config);
    assert!(!draft.drawing_shape_recognition_grid_snap);

    draft.set_toggle(ToggleField::DrawingShapeRecognitionGridSnap, true);
    assert!(
        draft
            .to_config(&config)
            .expect("valid draft")
            .drawing
            .shape_recognition_grid_snap
    );
}

#[test]
fn shape_pen_recognition_feedback_round_trips() {
    let mut config = Config::default();
    assert!(config.drawing.shape_recognition_feedback);
    config.drawing.shape_recognition_feedback = false;

    let mut draft = ConfigDraft::from_config(&config);
    assert!(!draft.drawing_shape_recognition_feedback);

    draft.set_toggle(ToggleField::DrawingShapeRecognitionFeedback, true);
    assert!(
        draft
            .to_config(&config)
            .expect("valid draft")
            .drawing
            .shape_recognition_feedback
    );
}

#[test]
fn board_grid_draft_preserves_patterns_and_rejects_invalid_spacing() {
    let mut config = Config::default();
    let mut boards = BoardsConfig::default();
    boards.items[1].grid = BoardGridConfig {
        kind: BoardGridKindConfig::IsometricDots,
        spacing: 20,
    };
    config.boards = Some(boards);
    let mut draft = ConfigDraft::from_config(&config);
    assert_eq!(
        draft.boards.items[1].grid_kind,
        BoardGridKind::IsometricDots
    );
    assert_eq!(
        draft.to_config(&config).unwrap().boards.unwrap().items[1].grid,
        config.boards.as_ref().unwrap().items[1].grid
    );
    for invalid in ["", "-1", "7", "201", "20.5", "paper"] {
        draft.boards.items[1].grid_spacing = invalid.to_string();
        assert!(draft.to_config(&config).is_err(), "{invalid}");
        assert_eq!(draft.boards.items[1].grid_spacing, invalid);
    }
}

/// The form errors a board draft produces, as `field: message` lines.
fn board_errors(edit: impl FnOnce(&mut ConfigDraft)) -> Vec<String> {
    let config = Config::default();
    let mut draft = ConfigDraft::from_config(&config);
    edit(&mut draft);
    match draft.to_config(&config) {
        Ok(_) => Vec::new(),
        Err(errors) => errors
            .into_iter()
            .map(|error| format!("{}: {}", error.field, error.message))
            .collect(),
    }
}

/// Core lowercases board ids on load, so an upper-case id could never be
/// saved as typed. The draft names the field and the id that would work.
#[test]
fn an_upper_case_board_id_is_refused_at_its_field() {
    let errors = board_errors(|draft| draft.boards.items[1].id = "Math".to_string());

    assert_eq!(
        errors,
        ["boards.items[1].id: Board ids are lowercase; use \"math\""]
    );
}

/// Core renames the second of two equal ids, so the draft refuses the
/// duplicate instead of letting Save fail on the rename.
#[test]
fn a_duplicate_board_id_is_refused_at_the_later_board() {
    let errors = board_errors(|draft| draft.boards.items[2].id = " whiteboard ".to_string());

    assert_eq!(
        errors,
        ["boards.items[2].id: Board 2 already uses the id \"whiteboard\""]
    );
}

/// Core inserts an Overlay board when none is left, so removing it used to
/// make Save impossible with no hint why.
#[test]
fn a_board_list_without_a_transparent_board_is_refused() {
    let errors = board_errors(|draft| {
        draft.boards.items.remove(0);
        draft.boards.ensure_default_exists();
    });

    assert_eq!(
        errors,
        ["boards.items: Keep one board with a Transparent background; the overlay draws on it"]
    );
}

/// Core drops boards beyond the maximum, so the draft names both numbers
/// and the two ways out.
#[test]
fn more_boards_than_the_maximum_are_refused() {
    let errors = board_errors(|draft| draft.boards.max_count = "2".to_string());

    assert_eq!(
        errors,
        ["boards.items: 5 boards exceed Max boards (2); remove a board or raise Max boards"]
    );
}

#[test]
fn a_zero_board_maximum_is_refused() {
    let errors = board_errors(|draft| {
        draft.boards.max_count = "0".to_string();
        draft.boards.items.truncate(1);
    });

    assert_eq!(errors, ["boards.max_count: Expected at least 1"]);
}

/// Every draft the board checks accept is one core leaves exactly as it is,
/// which is what lets Save write it.
#[test]
fn a_board_draft_the_checks_accept_saves_unchanged() {
    let config = Config::default();
    let mut draft = ConfigDraft::from_config(&config);
    draft.boards.items[1].id = "math".to_string();
    draft.boards.items[2].id = String::new();
    draft.boards.max_count = "5".to_string();
    draft.boards.items.swap(0, 2);
    draft.boards.ensure_default_exists();

    let saved = draft.to_config(&config).expect("valid board draft");

    if let Err(error) = saved.validate_for_save() {
        panic!("{error}");
    }
}
use super::super::fields::{
    ArrowStyleOption, DragMouseButton, DragToolField, DragToolOption, FontWeightOption,
    InputHudModeOption, InputHudPositionOption, LanguageOption, OverrideOption, PdfFitModeOption,
    PdfLabelContentModeOption, PdfOrientationOption, PdfPageSizeOption,
    PdfTransparentBackgroundOption, QuadField, ReducedMotionOption, RegionPickerOption,
    SessionStorageModeOption, TextField, ToggleField, ToolOption, ToolbarLayoutModeOption,
    ToolbarOverrideField, ToolbarRebindModifierOption, UiThemeOption,
};

#[test]
fn config_draft_round_trips_toolbar_rebind_modifier() {
    let mut config = Config::default();
    config.ui.toolbar.rebind_modifier = ToolbarRebindModifier::CtrlAlt;
    let mut draft = ConfigDraft::from_config(&config);
    assert_eq!(
        draft.ui_toolbar_rebind_modifier,
        ToolbarRebindModifierOption::CtrlAlt
    );

    draft.ui_toolbar_rebind_modifier = ToolbarRebindModifierOption::ShiftAlt;
    let round_trip = draft
        .to_config(&config)
        .expect("toolbar modifier round trip");
    assert_eq!(
        round_trip.ui.toolbar.rebind_modifier,
        ToolbarRebindModifier::ShiftAlt
    );
}

#[test]
fn config_draft_round_trips_arrow_style() {
    // Without this the configurator is a one-way door for the key: a config
    // that sets a style loads as Standard in the UI, and saving anything from
    // any tab writes that Standard back over the user's choice.
    let mut config = Config::default();
    config.arrow.style = ArrowStyle::Curved;
    let mut draft = ConfigDraft::from_config(&config);
    assert_eq!(draft.arrow_style, ArrowStyleOption::Curved);

    draft.arrow_style = ArrowStyleOption::Double;
    let round_trip = draft.to_config(&config).expect("arrow style round trip");
    assert_eq!(round_trip.arrow.style, ArrowStyle::Double);
}

#[test]
fn every_arrow_style_survives_the_configurator() {
    // The combo row lists these by index, so a variant missing from either
    // conversion arm silently maps to the wrong style rather than failing.
    for option in ArrowStyleOption::list() {
        let config = Config::default();
        let mut draft = ConfigDraft::from_config(&config);
        draft.arrow_style = option;
        let round_trip = draft.to_config(&config).expect("arrow style round trip");
        assert_eq!(round_trip.arrow.style, option.to_style());
        assert_eq!(
            ArrowStyleOption::from_style(round_trip.arrow.style),
            option,
            "{} did not survive the round trip",
            option.label()
        );
    }
}

#[test]
fn config_draft_round_trips_status_bar_interactive() {
    let config = Config::default();
    let mut draft = ConfigDraft::from_config(&config);
    assert!(draft.ui_status_bar_interactive, "defaults to interactive");

    draft.set_toggle(ToggleField::UiStatusBarInteractive, false);
    let round_trip = draft
        .to_config(&config)
        .expect("status bar interactive round trip");
    assert!(!round_trip.ui.status_bar_interactive);
}

#[test]
fn config_draft_round_trips_automatic_onboarding_preference() {
    let config = Config::default();
    let mut draft = ConfigDraft::from_config(&config);
    assert!(
        draft.ui_show_onboarding_hints,
        "automatic guidance defaults on"
    );

    draft.set_toggle(ToggleField::UiShowOnboardingHints, false);
    let round_trip = draft
        .to_config(&config)
        .expect("onboarding preference should round trip");
    assert!(!round_trip.ui.show_onboarding_hints);
}

#[test]
fn config_draft_round_trips_scroll_passthrough() {
    let config = Config::default();
    let mut draft = ConfigDraft::from_config(&config);
    assert!(!draft.ui_scroll_passthrough);

    draft.set_toggle(ToggleField::UiScrollPassthrough, true);
    let round_trip = draft
        .to_config(&config)
        .expect("scroll passthrough should round trip");
    assert!(round_trip.ui.scroll_passthrough);
}

#[test]
fn config_draft_round_trips_shape_size_readout_preference() {
    let mut config = Config::default();
    config.ui.show_shape_size_readout = false;
    let mut draft = ConfigDraft::from_config(&config);
    assert!(!draft.ui_show_shape_size_readout);

    draft.set_toggle(ToggleField::UiShowShapeSizeReadout, true);
    let round_trip = draft
        .to_config(&config)
        .expect("shape size readout preference should round trip");
    assert!(round_trip.ui.show_shape_size_readout);
}

#[test]
fn config_draft_round_trips_light_mode_toast_preference() {
    let mut config = Config::default();
    config.ui.show_light_mode_toasts = false;
    let mut draft = ConfigDraft::from_config(&config);
    assert!(!draft.ui_show_light_mode_toasts);

    draft.set_toggle(ToggleField::UiShowLightModeToasts, true);
    let round_trip = draft
        .to_config(&config)
        .expect("light mode toast preference should round trip");
    assert!(round_trip.ui.show_light_mode_toasts);
}

#[test]
fn config_draft_round_trips_text_halo_preference() {
    let mut config = Config::default();
    config.drawing.text_halo_enabled = false;
    let mut draft = ConfigDraft::from_config(&config);
    assert!(!draft.drawing_text_halo_enabled);

    draft.set_toggle(ToggleField::DrawingTextHalo, true);
    let round_trip = draft
        .to_config(&config)
        .expect("text halo preference should round trip");
    assert!(round_trip.drawing.text_halo_enabled);
}

#[test]
fn config_draft_round_trips_region_capture_settings() {
    let config = Config::default();
    let mut draft = ConfigDraft::from_config(&config);
    assert_eq!(draft.capture.region_picker, RegionPickerOption::Native);
    assert!(draft.capture.region_show_size_readout);
    assert!(!draft.capture.region_show_loupe);
    assert!(draft.capture.region_show_legend);

    draft.capture.region_picker = RegionPickerOption::Slurp;
    draft.set_toggle(ToggleField::CaptureRegionShowSizeReadout, false);
    draft.set_toggle(ToggleField::CaptureRegionShowLoupe, true);
    draft.set_toggle(ToggleField::CaptureRegionShowLegend, false);

    let round_trip = draft
        .to_config(&config)
        .expect("region capture settings should round trip");
    assert_eq!(round_trip.capture.region.picker, RegionPicker::Slurp);
    assert!(!round_trip.capture.region.show_size_readout);
    assert!(round_trip.capture.region.show_loupe);
    assert!(!round_trip.capture.region.show_legend);
}

#[test]
fn config_draft_round_trips_the_font_cycle_list() {
    let mut config = Config::default();
    config.drawing.font_cycle = vec![
        "Sans".to_string(),
        "JetBrains Mono".to_string(),
        "Noto Serif".to_string(),
    ];

    let draft = ConfigDraft::from_config(&config);
    assert_eq!(
        draft.drawing_font_cycle.entries(),
        config.drawing.font_cycle
    );

    let round_trip = draft
        .to_config(&config)
        .expect("font cycle should round trip");
    assert_eq!(round_trip.drawing.font_cycle, config.drawing.font_cycle);
}

#[test]
fn an_emptied_font_cycle_turns_the_action_off_rather_than_restoring_defaults() {
    let config = Config::default();
    let mut draft = ConfigDraft::from_config(&config);

    draft.drawing_font_cycle.clear();

    let round_trip = draft.to_config(&config).expect("config");
    assert!(round_trip.drawing.font_cycle.is_empty());
}

#[test]
fn a_family_name_containing_a_comma_now_round_trips() {
    // The editor used to hold this list as one comma-separated line, so a
    // family whose own name contained a comma could not survive being edited.
    // The list is a list now; there is nothing left to parse.
    let mut config = Config::default();
    config.drawing.font_cycle = vec!["Weird, Font".to_string(), "Sans".to_string()];

    let mut draft = ConfigDraft::from_config(&config);
    assert_eq!(
        draft.drawing_font_cycle.entries(),
        config.drawing.font_cycle
    );

    // An unrelated edit elsewhere still saves the list untouched.
    draft.set_text(TextField::DrawingThickness, "5".to_string());
    let round_trip = draft.to_config(&config).expect("config");
    assert_eq!(round_trip.drawing.font_cycle, config.drawing.font_cycle);
}

#[test]
fn blank_font_cycle_entries_are_dropped_on_save() {
    // A row can only be set from the installed list, so this is belt and
    // braces against a config file that carried one.
    let mut config = Config::default();
    config.drawing.font_cycle = vec![
        "  Sans  ".to_string(),
        String::new(),
        "   ".to_string(),
        "Serif".to_string(),
    ];

    let draft = ConfigDraft::from_config(&config);
    let round_trip = draft.to_config(&config).expect("config");

    assert_eq!(round_trip.drawing.font_cycle, ["Sans", "Serif"]);
}

#[test]
fn config_draft_round_trips_capture_drawing_preference() {
    let config = Config::default();
    let mut draft = ConfigDraft::from_config(&config);
    assert!(draft.capture.include_drawings);

    draft.set_toggle(ToggleField::CaptureIncludeDrawings, false);
    let round_trip = draft
        .to_config(&config)
        .expect("capture drawing preference should round trip");
    assert!(!round_trip.capture.include_drawings);
}
use super::super::{ColorMode, NamedColorOption};
use super::{ConfigDraft, RenderProfileSelectionOption};
use wayscriber::config::{
    ColorSpec, Config, ConfigDocument, InputHudMode, InputHudPosition, Language, PdfFitMode,
    PdfLabelContentMode, PdfLabelPosition, PdfOrientation, PdfPageSize, PdfTransparentBackground,
    PresetToolStatesConfig, QuickColorConfig, ReducedMotion, RenderColorMappingConfig,
    RenderProfileConfig, RenderProfileExportMode, ToolPresetConfig, ToolbarItemOrderConfig,
    ToolbarItemOrderGroup, ToolbarItemsConfig, ToolbarSectionFlag, UiTheme, XdgFocusLossBehavior,
    toolbar_item_ids as ids,
};
use wayscriber::input::{DragTool, PerToolDrawingSettings, Tool};

#[test]
fn config_draft_to_config_reports_errors() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    draft.drawing_default_thickness = "nope".to_string();
    draft.click_highlight_duration_ms = "nan".to_string();
    draft.drawing_color = ColorInput {
        mode: ColorMode::Named,
        name: " ".to_string(),
        rgb: ["0".to_string(), "0".to_string(), "0".to_string()],
        selected_named: NamedColorOption::Custom,
    };

    let errors = draft
        .to_config(&Config::default())
        .expect_err("expected validation errors");
    let fields: Vec<&str> = errors.iter().map(|err| err.field.as_str()).collect();

    assert!(fields.contains(&"drawing.default_thickness"));
    assert!(fields.contains(&"ui.click_highlight.duration_ms"));
    assert!(fields.contains(&"drawing.default_color"));
}

#[test]
fn config_draft_to_config_rejects_out_of_range_numbers() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    draft.drawing_default_thickness = "99".to_string();
    draft.arrow_angle = "90".to_string();
    draft.history.undo_all_delay_ms = "1".to_string();

    let errors = draft
        .to_config(&Config::default())
        .expect_err("out-of-range numbers must not convert");
    let fields: Vec<&str> = errors.iter().map(|err| err.field.as_str()).collect();

    assert!(fields.contains(&"drawing.default_thickness"));
    assert!(fields.contains(&"arrow.angle_degrees"));
    assert!(fields.contains(&"history.undo_all_delay_ms"));
}

#[test]
fn config_draft_rejects_path_escaping_save_names() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    draft.capture.filename_template = "../evil_%Y".to_string();
    draft.capture.format = "png/../../x".to_string();
    draft.export_pdf_filename_template = "foo/bar".to_string();

    let errors = draft
        .to_config(&Config::default())
        .expect_err("path-escaping save names must not save");
    let fields: Vec<&str> = errors.iter().map(|err| err.field.as_str()).collect();

    assert!(fields.contains(&"capture.filename_template"));
    assert!(fields.contains(&"capture.format"));
    assert!(fields.contains(&"export.pdf.filename_template"));
}

#[test]
fn sparse_configurator_no_op_save_remains_byte_for_byte_sparse() {
    let temp = test_temp::tempdir().expect("create temp directory");
    let path = temp.path().join("config.toml");
    let original = format!(
        "config_revision = {}\n# intentionally sparse\n",
        config::CURRENT_CONFIG_REVISION
    );
    fs::write(&path, &original).expect("write sparse config");
    let document = ConfigDocument::load_from_path(&path).expect("load sparse config");
    let draft = ConfigDraft::from_config(document.config());
    let updated = draft
        .to_config(document.config())
        .expect("convert untouched sparse draft");

    document
        .save_with_backup(updated)
        .expect("save untouched sparse draft");

    assert_eq!(
        fs::read_to_string(path).expect("read sparse config"),
        original
    );
}

#[test]
fn config_draft_round_trips_precise_floats_without_truncation() {
    let mut config = Config::default();
    config.drawing.default_thickness = 1.234_567_890_123_45;
    config.ui.toolbar.top_offset = -9.876_543_210_987_65;
    config.export.pdf.custom_width = 812.345_678_901_234;

    let draft = ConfigDraft::from_config(&config);
    let round_trip = draft
        .to_config(&config)
        .expect("precise floats should round trip");

    assert_eq!(
        round_trip.drawing.default_thickness.to_bits(),
        config.drawing.default_thickness.to_bits()
    );
    assert_eq!(
        round_trip.ui.toolbar.top_offset.to_bits(),
        config.ui.toolbar.top_offset.to_bits()
    );
    assert_eq!(
        round_trip.export.pdf.custom_width.to_bits(),
        config.export.pdf.custom_width.to_bits()
    );
}

#[test]
fn sparse_configurator_edit_adds_only_the_edited_field_path() {
    let temp = test_temp::tempdir().expect("create temp directory");
    let path = temp.path().join("config.toml");
    fs::write(&path, "# intentionally sparse\n").expect("write sparse config");
    let document = ConfigDocument::load_from_path(&path).expect("load sparse config");
    let mut draft = ConfigDraft::from_config(document.config());
    draft.performance_max_fps_no_vsync = "144".to_string();
    let updated = draft
        .to_config(document.config())
        .expect("convert sparse draft edit");

    document
        .save_with_backup(updated)
        .expect("save sparse draft edit");

    let saved = fs::read_to_string(path).expect("read sparse config");
    assert!(saved.contains("# intentionally sparse"));
    assert!(saved.contains("[performance]"));
    assert!(saved.contains("max_fps_no_vsync = 144"));
    assert!(saved.find("# intentionally sparse").unwrap() < saved.find("[performance]").unwrap());
    assert!(!saved.contains("[drawing]"));
    assert!(!saved.contains("[drawing.drag_tools"));
    assert!(!saved.contains("[boards]"));
    assert!(!saved.contains("[[boards.items]]"));
}

#[test]
fn config_draft_round_trips_quick_colors() {
    let mut config = Config::default();
    config.drawing.quick_colors.entries = vec![
        QuickColorConfig {
            label: "Blush".to_string(),
            color: ColorSpec::Name("#FFB3BA".to_string()),
        },
        QuickColorConfig {
            label: "Ink".to_string(),
            color: ColorSpec::Rgb([1, 2, 3]),
        },
    ];

    let draft = ConfigDraft::from_config(&config);
    assert_eq!(draft.drawing_quick_colors.entries[0].label, "Blush");
    assert_eq!(
        draft.drawing_quick_colors.entries[0].color.summary(),
        "#FFB3BA"
    );
    assert_eq!(draft.drawing_quick_colors.entries[1].label, "Ink");
    assert_eq!(
        draft.drawing_quick_colors.entries[1].color.rgb,
        ["1", "2", "3"]
    );

    let round_trip = draft
        .to_config(&Config::default())
        .expect("expected quick colors to round trip");

    assert_eq!(
        round_trip.drawing.quick_colors.entries[0],
        QuickColorConfig {
            label: "Blush".to_string(),
            color: ColorSpec::Name("#FFB3BA".to_string())
        }
    );
    assert_eq!(
        round_trip.drawing.quick_colors.entries[1],
        QuickColorConfig {
            label: "Ink".to_string(),
            color: ColorSpec::Rgb([1, 2, 3])
        }
    );
}

/// A save rebuilds the draft in the window's language, so a translated value
/// would come back on the next save.
#[test]
fn a_config_saved_in_chinese_keeps_its_font_and_color_names() {
    test_env::in_language_child(
        concat!(
            module_path!(),
            "::a_config_saved_in_chinese_keeps_its_font_and_color_names"
        ),
        || {
            i18n::set_language(domain::Language::SimplifiedChinese);
            let mut config = Config::default();
            config.drawing.font_style = "italic".to_string();
            config.drawing.font_weight = "light".to_string();
            config.drawing.default_color = ColorSpec::Name("blue".to_string());
            config.drawing.quick_colors.entries = vec![QuickColorConfig {
                label: "Leaf".to_string(),
                color: ColorSpec::Name("green".to_string()),
            }];

            let draft = ConfigDraft::from_config(&config);
            assert_eq!(draft.drawing_font_style, "italic");
            assert_eq!(draft.drawing_font_weight, "light");
            let saved = draft.to_config(&config).expect("unchanged draft");

            assert_eq!(saved.drawing.font_style, "italic");
            assert_eq!(saved.drawing.font_weight, "light");
            assert_eq!(
                saved.drawing.default_color,
                ColorSpec::Name("blue".to_string())
            );
            assert_eq!(
                saved.drawing.quick_colors.entries[0].color,
                ColorSpec::Name("green".to_string())
            );
            if let Err(error) = saved.validate_for_save() {
                panic!("{error}");
            }

            // Repair values written by versions that translated stored names,
            // including names entered in the custom-name field.
            let mut legacy = config;
            legacy.drawing.default_color = ColorSpec::Name("红色".to_string());
            legacy.drawing.quick_colors.entries[0].color = ColorSpec::Name("绿色".to_string());
            let mut draft = ConfigDraft::from_config(&legacy);
            let slot = draft.presets.slot_mut(1).expect("first preset slot");
            slot.enabled = true;
            slot.color.name = "蓝色".to_string();
            slot.color.selected_named = NamedColorOption::Custom;
            let repaired = draft
                .to_config(&legacy)
                .expect("translated legacy colors can be saved");
            assert_eq!(
                repaired.drawing.default_color,
                ColorSpec::Name("red".to_string())
            );
            assert_eq!(
                repaired.drawing.quick_colors.entries[0].color,
                ColorSpec::Name("green".to_string())
            );
            assert_eq!(
                repaired.presets.slot(1).expect("saved preset").color,
                ColorSpec::Name("blue".to_string())
            );
        },
    );
}

#[test]
fn config_draft_preserves_implicit_quick_color_defaults() {
    let config = Config::default();
    let draft = ConfigDraft::from_config(&config);

    let saved = draft
        .to_config(&config)
        .expect("expected implicit quick colors to save");

    assert_eq!(saved.drawing.quick_colors.configured_entry_count(), None);
    assert!(saved.drawing.quick_colors.is_implicit_default());
}

#[test]
fn config_draft_preserves_sparse_explicit_quick_colors_without_padding_the_file() {
    let temp = test_temp::tempdir().expect("create temp directory");
    let path = temp.path().join("config.toml");
    let original = format!(
        r#"config_revision = {}
[[drawing.quick_colors]]
label = "Only configured color"
color = "blue"
"#,
        config::CURRENT_CONFIG_REVISION
    );
    fs::write(&path, &original).expect("write sparse quick colors");
    let document = ConfigDocument::load_from_path(&path).expect("load sparse quick colors");
    assert_eq!(
        document
            .config()
            .drawing
            .quick_colors
            .configured_entry_count(),
        Some(1)
    );

    let draft = ConfigDraft::from_config(document.config());
    assert_eq!(draft.drawing_quick_colors.entries.len(), 8);
    let updated = draft
        .to_config(document.config())
        .expect("untouched sparse quick colors should round trip");
    assert_eq!(
        updated.drawing.quick_colors.configured_entry_count(),
        Some(1)
    );
    assert_eq!(updated.drawing.quick_colors.entries.len(), 1);

    document
        .save_with_backup(updated)
        .expect("save sparse quick colors");
    assert_eq!(
        fs::read_to_string(path).expect("read sparse quick colors"),
        original
    );
}

#[test]
fn config_draft_marks_changed_quick_colors_explicit() {
    let config = Config::default();
    let mut draft = ConfigDraft::from_config(&config);
    draft.drawing_quick_colors.entries[8].label = "Pool cyan".to_string();

    let saved = draft
        .to_config(&config)
        .expect("expected changed quick colors to save");

    assert_eq!(
        saved.drawing.quick_colors.configured_entry_count(),
        Some(draft.drawing_quick_colors.entries.len())
    );
}

#[test]
fn config_draft_reorders_and_removes_quick_colors() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    assert_eq!(draft.drawing_quick_colors.entries.len(), 11);
    draft.drawing_quick_colors.entries[0].label = "First".to_string();
    draft.drawing_quick_colors.entries[1].label = "Second".to_string();

    assert!(draft.drawing_quick_colors.move_entry(1, -1));
    assert_eq!(draft.drawing_quick_colors.entries[0].label, "Second");

    assert!(draft.drawing_quick_colors.remove_entry(10));
    assert_eq!(draft.drawing_quick_colors.entries.len(), 10);
    assert!(draft.drawing_quick_colors.remove_entry(9));
    assert_eq!(draft.drawing_quick_colors.entries.len(), 9);
    assert!(draft.drawing_quick_colors.remove_entry(8));
    assert_eq!(draft.drawing_quick_colors.entries.len(), 8);
    assert!(!draft.drawing_quick_colors.remove_entry(1));

    draft.drawing_quick_colors.add_entry();
    assert_eq!(draft.drawing_quick_colors.entries.len(), 9);
    assert!(draft.drawing_quick_colors.remove_entry(8));
    assert_eq!(draft.drawing_quick_colors.entries.len(), 8);
}

#[test]
fn config_draft_switches_quick_color_named_hex_to_rgb_without_stale_rgb() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    {
        let entry = &mut draft.drawing_quick_colors.entries[1];
        entry.color.mode = ColorMode::Named;
        entry.color.selected_named = NamedColorOption::Custom;
        entry.color.name = "#123456".to_string();
        entry.color.sync_rgb_from_preview();
        entry.color.mode = ColorMode::Rgb;
    }

    let round_trip = draft
        .to_config(&Config::default())
        .expect("expected quick color RGB to save");

    assert_eq!(
        round_trip.drawing.quick_colors.entries[1].color,
        ColorSpec::Rgb([18, 52, 86])
    );
}

#[test]
fn config_draft_rejects_invalid_quick_colors() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    {
        let entry = &mut draft.drawing_quick_colors.entries[1];
        entry.color.mode = ColorMode::Named;
        entry.color.selected_named = NamedColorOption::Custom;
        entry.color.name = "#GG0000".to_string();
    }
    {
        let entry = &mut draft.drawing_quick_colors.entries[5];
        entry.color.mode = ColorMode::Named;
        entry.color.selected_named = NamedColorOption::Custom;
        entry.color.name = "chartreuse".to_string();
    }
    let errors = draft
        .to_config(&Config::default())
        .expect_err("expected invalid quick color errors");
    let fields: Vec<&str> = errors.iter().map(|err| err.field.as_str()).collect();

    assert!(fields.contains(&"drawing.quick_colors[1].color"));
    assert!(fields.contains(&"drawing.quick_colors[5].color"));
}

#[test]
fn config_draft_materializes_missing_quick_color_slots_and_labels() {
    let mut config = Config::default();
    config.drawing.quick_colors.entries = vec![QuickColorConfig {
        label: String::new(),
        color: ColorSpec::Name("blue".to_string()),
    }];

    let mut draft = ConfigDraft::from_config(&config);
    assert_eq!(draft.drawing_quick_colors.entries.len(), 8);
    assert_eq!(draft.drawing_quick_colors.entries[0].label, "Red");
    assert_eq!(draft.drawing_quick_colors.entries[1].label, "Green");

    draft.drawing_quick_colors.entries[0].label = " ".to_string();
    let round_trip = draft
        .to_config(&Config::default())
        .expect("blank labels should save with fallback labels");

    assert_eq!(round_trip.drawing.quick_colors.entries[0].label, "Red");
}

#[test]
fn config_draft_accepts_quick_color_hex_string() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    let entry = &mut draft.drawing_quick_colors.entries[0];
    entry.color.mode = ColorMode::Named;
    entry.color.selected_named = NamedColorOption::Custom;
    entry.color.name = "#FFB3BA".to_string();

    let round_trip = draft
        .to_config(&Config::default())
        .expect("expected quick color hex to save");

    assert_eq!(
        round_trip.drawing.quick_colors.entries[0].color,
        ColorSpec::Name("#FFB3BA".to_string())
    );
}

#[test]
fn config_draft_to_config_trims_custom_directory() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    draft.session_storage_mode = SessionStorageModeOption::Custom;
    draft.session_custom_directory = "   ".to_string();

    let config = draft
        .to_config(&Config::default())
        .expect("to_config should succeed");
    assert!(config.session.custom_directory.is_none());
}

#[test]
fn config_draft_round_trips_the_input_hud_section() {
    let mut config = Config::default();
    config.ui.input_hud.enabled = true;
    config.ui.input_hud.mode = InputHudMode::System;
    config.ui.input_hud.position = InputHudPosition::TopRight;
    config.ui.input_hud.show_mouse = false;
    config.ui.input_hud.show_bare_modifiers = false;
    config.ui.input_hud.combine_repeats = false;
    config.ui.input_hud.display_ms = 900;
    config.ui.input_hud.fade_ms = 120;
    config.ui.input_hud.max_entries = 3;
    config.ui.input_hud.font_size = 24.0;
    config.presenter_mode.enable_input_hud = true;

    let draft = ConfigDraft::from_config(&config);
    assert!(draft.input_hud_enabled);
    assert_eq!(draft.input_hud_mode, InputHudModeOption::System);
    assert_eq!(draft.input_hud_position, InputHudPositionOption::TopRight);
    assert!(draft.presenter_enable_input_hud);

    let round_trip = draft
        .to_config(&Config::default())
        .expect("expected config to round trip");
    assert!(round_trip.ui.input_hud.enabled);
    assert_eq!(round_trip.ui.input_hud.mode, InputHudMode::System);
    assert_eq!(round_trip.ui.input_hud.position, InputHudPosition::TopRight);
    assert!(!round_trip.ui.input_hud.show_mouse);
    assert!(!round_trip.ui.input_hud.show_bare_modifiers);
    assert!(!round_trip.ui.input_hud.combine_repeats);
    assert_eq!(round_trip.ui.input_hud.display_ms, 900);
    assert_eq!(round_trip.ui.input_hud.fade_ms, 120);
    assert_eq!(round_trip.ui.input_hud.max_entries, 3);
    assert_eq!(round_trip.ui.input_hud.font_size, 24.0);
    assert!(round_trip.presenter_mode.enable_input_hud);
}

#[test]
fn config_draft_reports_invalid_input_hud_numbers() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    draft.input_hud_display_ms = "soon".to_string();
    draft.input_hud_max_entries = "many".to_string();

    let errors = draft
        .to_config(&Config::default())
        .expect_err("expected validation errors");
    let fields: Vec<&str> = errors.iter().map(|err| err.field.as_str()).collect();

    assert!(fields.contains(&"ui.input_hud.display_ms"));
    assert!(fields.contains(&"ui.input_hud.max_entries"));
}

#[test]
fn config_draft_round_trips_light_mode_click_highlight_policy() {
    let mut config = Config::default();
    config.ui.click_highlight.force_in_light_mode = false;

    let draft = ConfigDraft::from_config(&config);
    assert!(!draft.click_highlight_force_in_light_mode);

    let round_trip = draft
        .to_config(&Config::default())
        .expect("expected config to round trip");
    assert!(!round_trip.ui.click_highlight.force_in_light_mode);
}

#[test]
fn config_draft_round_trips_toolbar_item_visibility_preserving_unknown_ids() {
    let mut config = Config::default();
    config.ui.toolbar.items = ToolbarItemsConfig {
        hidden: vec![
            "future.toolbar.item".to_string(),
            ids::SIDE_ACTIONS_UNDO_ALL.as_str().to_string(),
            ids::SIDE_ACTIONS_UNDO_ALL.as_str().to_string(),
        ],
        shown: Vec::new(),
        order: ToolbarItemOrderConfig::default(),
    };

    let mut draft = ConfigDraft::from_config(&config);
    draft.set_toolbar_item_visible(ids::SIDE_ACTIONS_UNDO_ALL, true);
    draft.set_toolbar_item_visible(ids::TOP_TOOL_PEN, false);

    let round_trip = draft
        .to_config(&config)
        .expect("expected config to round trip");

    assert_eq!(
        round_trip.ui.toolbar.items.hidden,
        vec![
            "future.toolbar.item".to_string(),
            ids::TOP_TOOL_PEN.as_str().to_string()
        ]
    );
}

#[test]
fn config_draft_preserves_legacy_toolbar_section_visibility_on_unrelated_save() {
    let mut config = Config::default();
    config.ui.toolbar.show_zoom_actions = false;

    let mut draft = ConfigDraft::from_config(&config);
    assert!(!draft.ui_toolbar_show_zoom_actions);
    assert!(
        draft
            .ui_toolbar_items
            .resolved()
            .hidden
            .contains(&ToolbarSectionFlag::ZoomActions.item_id())
    );

    draft.ui_toolbar_use_icons = !draft.ui_toolbar_use_icons;
    let round_trip = draft
        .to_config(&config)
        .expect("expected legacy toolbar visibility to round trip");

    assert!(!round_trip.ui.toolbar.show_zoom_actions);
    assert!(
        round_trip
            .ui
            .toolbar
            .items
            .resolved()
            .hidden
            .contains(&ToolbarSectionFlag::ZoomActions.item_id())
    );
}

#[test]
fn config_draft_applies_active_mode_override_before_folding_legacy_visibility() {
    for (legacy_value, override_value) in [(true, false), (false, true)] {
        let mut config = Config::default();
        config.ui.toolbar.show_presets = legacy_value;
        config.ui.toolbar.mode_overrides.regular.show_presets = Some(override_value);

        let mut draft = ConfigDraft::from_config(&config);
        assert_eq!(draft.ui_toolbar_show_presets, override_value);
        let resolved = draft.ui_toolbar_items.resolved();
        let presets_id = ToolbarSectionFlag::Presets.item_id();
        assert!(!resolved.shown.contains(&presets_id));
        assert!(!resolved.hidden.contains(&presets_id));

        draft.ui_toolbar_use_icons = !draft.ui_toolbar_use_icons;
        let round_trip = draft
            .to_config(&config)
            .expect("expected active mode override to survive an unrelated save");

        assert_eq!(round_trip.ui.toolbar.show_presets, override_value);
        let resolved = round_trip.ui.toolbar.items.resolved();
        assert!(!resolved.shown.contains(&presets_id));
        assert!(!resolved.hidden.contains(&presets_id));
    }
}

#[test]
fn active_toolbar_mode_override_refreshes_effective_section_visibility() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    assert!(draft.ui_toolbar_show_presets);

    draft.set_toolbar_override(
        ToolbarLayoutModeOption::Regular,
        ToolbarOverrideField::ShowPresets,
        OverrideOption::Off,
    );

    assert!(!draft.ui_toolbar_show_presets);
}

#[test]
fn config_draft_round_trips_toolbar_item_order_preserving_unknown_ids() {
    let mut config = Config::default();
    config.ui.toolbar.items.order.top_tools = vec![
        "future.toolbar.item".to_string(),
        ids::TOP_TOOL_PEN.as_str().to_string(),
        ids::TOP_TOOL_SELECT.as_str().to_string(),
    ];

    let mut draft = ConfigDraft::from_config(&config);
    draft.move_toolbar_item(ToolbarItemOrderGroup::TopTools, ids::TOP_TOOL_PEN, 1);

    let round_trip = draft
        .to_config(&config)
        .expect("expected config to round trip");

    assert!(
        round_trip
            .ui
            .toolbar
            .items
            .order
            .top_tools
            .contains(&"future.toolbar.item".to_string())
    );
}

#[test]
fn config_draft_round_trips_render_profiles() {
    let mut config = Config::default();
    config.render_profiles.active = Some("print".to_string());
    config.render_profiles.apply_to_canvas = true;
    config.render_profiles.apply_to_ui = false;
    config.render_profiles.export = RenderProfileExportMode::Profile;
    config.render_profiles.export_profile = Some("export".to_string());
    config.render_profiles.profiles = vec![
        RenderProfileConfig {
            id: "print".to_string(),
            name: "Print".to_string(),
            mappings: vec![RenderColorMappingConfig {
                from: "#000000".to_string(),
                to: "#FFFFFF".to_string(),
            }],
        },
        RenderProfileConfig {
            id: "export".to_string(),
            name: "Export".to_string(),
            mappings: vec![RenderColorMappingConfig {
                from: "#FF0000".to_string(),
                to: "#00FF00".to_string(),
            }],
        },
    ];

    let draft = ConfigDraft::from_config(&config);
    let round_trip = draft
        .to_config(&config)
        .expect("expected render profiles to round trip");

    assert_eq!(round_trip.render_profiles.active.as_deref(), Some("print"));
    assert!(!round_trip.render_profiles.apply_to_ui);
    assert_eq!(
        round_trip.render_profiles.export,
        RenderProfileExportMode::Profile
    );
    assert_eq!(
        round_trip.render_profiles.export_profile.as_deref(),
        Some("export")
    );
    assert_eq!(round_trip.render_profiles.profiles.len(), 2);
    assert_eq!(
        round_trip.render_profiles.profiles[0].mappings[0].from,
        "#000000"
    );
}

#[test]
fn config_draft_round_trips_board_pan_settings() {
    let mut config = Config::default();
    config.boards = Some(BoardsConfig {
        pan_enabled: false,
        show_pan_badge: false,
        ..Default::default()
    });

    let draft = ConfigDraft::from_config(&config);
    assert!(!draft.boards.pan_enabled);
    assert!(!draft.boards.show_pan_badge);

    let round_trip = draft
        .to_config(&config)
        .expect("board pan settings should round trip");
    let boards = round_trip.boards.expect("boards section should be saved");
    assert!(!boards.pan_enabled);
    assert!(!boards.show_pan_badge);
}

#[test]
fn config_draft_round_trips_pdf_export() {
    let mut config = Config::default();
    config.export.pdf.filename_template = Some("board_%Y".to_string());
    config.export.pdf.all_boards_filename_template = Some("all_%Y".to_string());
    config.export.pdf.page_size = PdfPageSize::Letter;
    config.export.pdf.orientation = PdfOrientation::Landscape;
    config.export.pdf.fit = PdfFitMode::FitContentToPage;
    config.export.pdf.transparent_background = PdfTransparentBackground::Desktop;
    config.export.pdf.custom_width = 900.0;
    config.export.pdf.custom_height = 700.0;
    config.export.pdf.content_source_padding = 32.0;
    config.export.pdf.labels.enabled = true;
    config.export.pdf.labels.position = PdfLabelPosition::TopRight;
    config.export.pdf.labels.content = PdfLabelContentMode::BoardAndPage;
    config.export.pdf.labels.template = "{board_name} {page}/{pages}".to_string();
    config.export.pdf.labels.font_family = "Serif".to_string();
    config.export.pdf.labels.font_size = 12.0;
    config.export.pdf.labels.margin = 18.0;
    config.export.pdf.labels.padding_x = 7.0;
    config.export.pdf.labels.padding_y = 4.0;
    config.export.pdf.labels.text_color = [0.2, 0.3, 0.4, 0.9];
    config.export.pdf.labels.background_enabled = false;
    config.export.pdf.labels.background_color = [0.8, 0.7, 0.6, 0.5];

    let draft = ConfigDraft::from_config(&config);
    assert_eq!(draft.export_pdf_page_size, PdfPageSizeOption::Letter);
    assert_eq!(
        draft.export_pdf_orientation,
        PdfOrientationOption::Landscape
    );
    assert_eq!(draft.export_pdf_fit, PdfFitModeOption::FitContentToPage);
    assert_eq!(
        draft.export_pdf_transparent_background,
        PdfTransparentBackgroundOption::Desktop
    );

    let round_trip = draft
        .to_config(&Config::default())
        .expect("expected PDF export to round trip");

    assert_eq!(
        round_trip.export.pdf.filename_template.as_deref(),
        Some("board_%Y")
    );
    assert_eq!(
        round_trip
            .export
            .pdf
            .all_boards_filename_template
            .as_deref(),
        Some("all_%Y")
    );
    assert_eq!(round_trip.export.pdf.page_size, PdfPageSize::Letter);
    assert_eq!(round_trip.export.pdf.orientation, PdfOrientation::Landscape);
    assert_eq!(round_trip.export.pdf.fit, PdfFitMode::FitContentToPage);
    assert_eq!(
        round_trip.export.pdf.transparent_background,
        PdfTransparentBackground::Desktop
    );
    assert_eq!(round_trip.export.pdf.content_source_padding, 32.0);
    assert!(round_trip.export.pdf.labels.enabled);
    assert_eq!(
        round_trip.export.pdf.labels.position,
        PdfLabelPosition::TopRight
    );
    assert_eq!(
        round_trip.export.pdf.labels.content,
        PdfLabelContentMode::BoardAndPage
    );
    assert!(!round_trip.export.pdf.labels.background_enabled);
    assert_eq!(
        round_trip.export.pdf.labels.text_color,
        [0.2, 0.3, 0.4, 0.9]
    );
    assert_eq!(
        round_trip.export.pdf.labels.background_color,
        [0.8, 0.7, 0.6, 0.5]
    );
    assert_eq!(
        round_trip.export.pdf.labels.template,
        "{board_name} {page}/{pages}"
    );
}

#[test]
fn config_draft_blocks_invalid_pdf_export_values() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    draft.export_pdf_label_template = "{missing}".to_string();
    draft.export_pdf_custom_width = "0".to_string();
    draft.export_pdf_content_source_padding = "-1".to_string();
    draft.export_pdf_label_font_size = "nan".to_string();
    draft
        .export_pdf_label_text_color
        .set_component(2, "nope".to_string());
    draft
        .export_pdf_label_background_color
        .set_component(0, "1.5".to_string());

    let errors = draft
        .to_config(&Config::default())
        .expect_err("expected PDF validation errors");
    let fields: Vec<&str> = errors.iter().map(|err| err.field.as_str()).collect();

    assert!(fields.contains(&"export.pdf.labels.template"));
    assert!(fields.contains(&"export.pdf.custom_width"));
    assert!(fields.contains(&"export.pdf.content_source_padding"));
    assert!(fields.contains(&"export.pdf.labels.font_size"));
    assert!(fields.contains(&"export.pdf.labels.text_color[2]"));
    assert!(fields.contains(&"export.pdf.labels.background_color[0]"));
}

#[test]
fn config_draft_blocks_empty_custom_pdf_template() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    draft.export_pdf_label_content = PdfLabelContentModeOption::CustomTemplate;
    draft.export_pdf_label_template = "   ".to_string();

    let errors = draft
        .to_config(&Config::default())
        .expect_err("expected empty template validation error");

    assert!(errors.iter().any(|err| {
        err.field == "export.pdf.labels.template" && err.message.contains("non-empty")
    }));
}

#[test]
fn config_draft_ignores_invalid_pdf_template_for_non_custom_label_content() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    draft.export_pdf_label_content = PdfLabelContentModeOption::DocumentPage;
    draft.export_pdf_label_template = "{missing}".to_string();

    let round_trip = draft
        .to_config(&Config::default())
        .expect("non-custom label content should ignore template errors");

    assert_eq!(
        round_trip.export.pdf.labels.content,
        PdfLabelContentMode::DocumentPage
    );
    assert_eq!(
        round_trip.export.pdf.labels.template,
        Config::default().export.pdf.labels.template
    );
}

#[test]
fn render_profile_selection_options_include_selectable_off() {
    let ids = vec!["print".to_string(), "projector".to_string()];

    assert_eq!(
        RenderProfileSelectionOption::list(&ids),
        vec![
            RenderProfileSelectionOption::Off,
            RenderProfileSelectionOption::Profile("print".to_string()),
            RenderProfileSelectionOption::Profile("projector".to_string()),
        ]
    );
    assert_eq!(
        RenderProfileSelectionOption::from_active("print", &ids),
        RenderProfileSelectionOption::Profile("print".to_string())
    );
    assert_eq!(
        RenderProfileSelectionOption::from_active("missing", &ids),
        RenderProfileSelectionOption::Off
    );
}

#[test]
fn config_draft_reports_invalid_render_profile_hex() {
    let mut draft = ConfigDraft::from_config(&Config::default());
    let mut profile = draft.render_profiles.new_profile();
    profile.mappings[0].from = "#GGGGGG".to_string();
    draft.render_profiles.profiles.push(profile);

    let errors = draft
        .to_config(&Config::default())
        .expect_err("expected invalid hex");

    assert!(
        errors
            .iter()
            .any(|error| error.field.contains("mappings[0].from"))
    );
}

#[test]
fn setters_update_draft_state() {
    let mut draft = ConfigDraft::from_config(&Config::default());

    draft.set_text(TextField::DrawingFontWeight, "weird".to_string());
    assert_eq!(draft.drawing_font_weight, "weird");
    assert_eq!(draft.drawing_font_weight_option, FontWeightOption::Custom);

    draft.set_text(TextField::DrawingColorName, "green".to_string());
    assert_eq!(draft.drawing_color.name, "green");
    assert_eq!(draft.drawing_color.selected_named, NamedColorOption::Green);

    draft.set_quad(QuadField::StatusBarBg, 2, "0.75".to_string());
    assert_eq!(draft.status_bar_bg_color.components[2], "0.75");

    draft.set_toggle(ToggleField::BoardsAutoCreate, true);
    draft.set_toggle(ToggleField::ArrowHeadAtEnd, true);
    assert!(draft.boards.auto_create);
    assert!(draft.arrow_head_at_end);

    draft.set_mouse_drag_tool(
        DragMouseButton::Left,
        DragToolField::Drag,
        DragToolOption::Default,
    );
    assert_eq!(draft.drawing_drag_tools.left.drag_tool, DragTool::Pen);

    draft.set_mouse_drag_tool(
        DragMouseButton::Right,
        DragToolField::Drag,
        DragToolOption::Pen,
    );
    assert_eq!(draft.drawing_drag_tools.right.drag_tool, DragTool::Pen);
}

#[test]
fn section_toggle_replaces_overlay_item_override_on_save() {
    let mut config = Config::default();
    config
        .ui
        .toolbar
        .items
        .set_hidden(ToolbarSectionFlag::Presets.item_id(), true);

    let mut draft = ConfigDraft::from_config(&config);
    assert!(!draft.ui_toolbar_show_presets);
    draft.set_toggle(ToggleField::UiToolbarShowPresets, true);

    let saved = draft
        .to_config(&config)
        .expect("toolbar config should save");
    let resolved = saved.ui.toolbar.items.resolved();
    assert!(
        !resolved
            .hidden
            .contains(&ToolbarSectionFlag::Presets.item_id())
    );
    assert!(
        resolved
            .shown
            .contains(&ToolbarSectionFlag::Presets.item_id())
    );
    assert!(
        config::resolve_section_visibility(
            saved.ui.toolbar.layout_mode,
            &saved.ui.toolbar.mode_overrides,
            &resolved,
        )
        .show_presets
    );
}

#[test]
fn config_draft_round_trips_zoom_chip_display() {
    use super::super::fields::ZoomChipDisplayOption;
    use wayscriber::config::ZoomChipDisplay;

    let default_draft = ConfigDraft::from_config(&Config::default());
    assert_eq!(
        default_draft.ui_toolbar_zoom_chip_display,
        ZoomChipDisplayOption::Always
    );
    let saved = default_draft
        .to_config(&Config::default())
        .expect("default draft should convert");
    assert_eq!(saved.ui.toolbar.zoom_chip_display, ZoomChipDisplay::Always);

    // The non-default option must survive the read → edit → write round
    // trip instead of being silently reset.
    let mut config = Config::default();
    config.ui.toolbar.zoom_chip_display = ZoomChipDisplay::WhileZoomed;
    let draft = ConfigDraft::from_config(&config);
    assert_eq!(
        draft.ui_toolbar_zoom_chip_display,
        ZoomChipDisplayOption::WhileZoomed
    );
    let saved = draft.to_config(&config).expect("draft should convert");
    assert_eq!(
        saved.ui.toolbar.zoom_chip_display,
        ZoomChipDisplay::WhileZoomed
    );
}

#[test]
fn config_draft_round_trips_toolbar_stroke_controls() {
    use super::super::fields::ToolbarStrokeControlsOption;
    use wayscriber::config::ToolbarStrokeControls;

    let default_draft = ConfigDraft::from_config(&Config::default());
    assert_eq!(
        default_draft.ui_toolbar_stroke_controls,
        ToolbarStrokeControlsOption::Panel
    );
    let saved = default_draft
        .to_config(&Config::default())
        .expect("default draft should convert");
    assert_eq!(
        saved.ui.toolbar.stroke_controls,
        ToolbarStrokeControls::Panel
    );

    for style in ToolbarStrokeControls::ALL {
        let mut config = Config::default();
        config.ui.toolbar.stroke_controls = style;
        let draft = ConfigDraft::from_config(&config);
        assert_eq!(draft.ui_toolbar_stroke_controls.to_config(), style);
        let saved = draft.to_config(&config).expect("draft should convert");
        assert_eq!(saved.ui.toolbar.stroke_controls, style);
    }

    let labels: Vec<_> = ToolbarStrokeControlsOption::list()
        .iter()
        .map(|option| option.label())
        .collect();
    assert_eq!(labels, ["Panel (default)", "Meters", "Steppers"]);
}

#[test]
fn config_draft_round_trips_chrome_visibility_preferences() {
    let mut config = Config::default();
    config.ui.show_floating_badge = false;
    config.ui.toolbar.show_zoom_chip = false;

    let draft = ConfigDraft::from_config(&config);
    assert!(!draft.ui_show_floating_badge);
    assert!(!draft.ui_toolbar_show_zoom_chip);

    let saved = draft.to_config(&config).expect("draft should convert");
    assert!(!saved.ui.show_floating_badge);
    assert!(!saved.ui.toolbar.show_zoom_chip);
}

#[test]
fn config_draft_round_trips_every_status_bar_content_preference() {
    use wayscriber::config::StatusBarItem;

    let mut config = Config::default();
    config.ui.status_bar_interactive = false;
    for item in StatusBarItem::ALL {
        config.ui.set_status_bar_item_visible(item, false);
    }

    config.ui.active_output_badge_always = true;

    let draft = ConfigDraft::from_config(&config);
    assert!(!draft.ui_status_bar_interactive);
    assert!(!draft.ui_active_output_badge);
    assert!(draft.ui_active_output_badge_always);
    assert!(!draft.ui_show_status_selection_info);
    assert!(!draft.ui_show_status_board_badge);
    assert!(!draft.ui_show_status_page_badge);
    assert!(!draft.ui_show_status_color);
    assert!(!draft.ui_show_status_tool);
    assert!(!draft.ui_show_status_size);
    assert!(!draft.ui_show_status_context_indicators);
    assert!(!draft.ui_show_toolbar_hint);
    assert!(!draft.ui_show_status_help);
    assert!(!draft.ui_show_status_about);

    let saved = draft.to_config(&config).expect("draft should convert");
    assert!(!saved.ui.status_bar_interactive);
    assert!(saved.ui.active_output_badge_always);
    for item in StatusBarItem::ALL {
        assert!(
            !saved.ui.status_bar_item_visible(item),
            "{item:?} should survive the configurator round trip"
        );
    }
}

#[test]
fn config_draft_round_trips_presets_and_history() {
    let mut config = Config::default();
    config.history.undo_all_delay_ms = 500;
    config.history.redo_all_delay_ms = 700;
    config.history.custom_section_enabled = true;
    config.history.custom_undo_delay_ms = 200;
    config.history.custom_redo_delay_ms = 300;
    config.history.custom_undo_steps = 12;
    config.history.custom_redo_steps = 9;

    config.presets.slot_count = 3;
    let mut tool_settings =
        PerToolDrawingSettings::new(ColorSpec::Name("black".to_string()).to_color(), 3.0);
    tool_settings.line.color = ColorSpec::Name("blue".to_string()).to_color();
    tool_settings.line.thickness = 9.0;
    let line_color = ColorSpec::from(tool_settings.line.color);
    let preset = ToolPresetConfig {
        name: Some("Primary".to_string()),
        tool: Tool::Line,
        color: line_color,
        size: 9.0,
        tool_settings: Some(PresetToolStatesConfig::from_runtime(&tool_settings, 18.0)),
        eraser_kind: None,
        eraser_mode: None,
        marker_opacity: Some(0.5),
        fill_enabled: Some(true),
        fill_color: Some(ColorSpec::Name("green".to_string())),
        font_size: Some(14.0),
        text_background_enabled: Some(false),
        arrow_length: Some(20.0),
        arrow_angle: Some(30.0),
        arrow_head_at_end: Some(true),
        polygon_sides: Some(7),
        show_status_bar: Some(false),
        drag_tools: None,
    };
    config.presets.set_slot(1, Some(preset));

    let draft = ConfigDraft::from_config(&config);
    let round_trip = draft
        .to_config(&config)
        .expect("expected config to round trip");

    assert_eq!(
        round_trip.history.undo_all_delay_ms,
        config.history.undo_all_delay_ms
    );
    assert_eq!(
        round_trip.history.redo_all_delay_ms,
        config.history.redo_all_delay_ms
    );
    assert_eq!(
        round_trip.history.custom_section_enabled,
        config.history.custom_section_enabled
    );
    assert_eq!(
        round_trip.history.custom_undo_delay_ms,
        config.history.custom_undo_delay_ms
    );
    assert_eq!(
        round_trip.history.custom_redo_delay_ms,
        config.history.custom_redo_delay_ms
    );
    assert_eq!(
        round_trip.history.custom_undo_steps,
        config.history.custom_undo_steps
    );
    assert_eq!(
        round_trip.history.custom_redo_steps,
        config.history.custom_redo_steps
    );
    assert_eq!(round_trip.presets.slot_count, config.presets.slot_count);
    assert_eq!(round_trip.presets.slot(1), config.presets.slot(1));
}

#[test]
fn preset_tool_change_loads_selected_tool_profile_values() {
    let mut config = Config::default();
    config.presets.slot_count = 3;
    let pen_color = ColorSpec::Rgb([10, 20, 30]);
    let marker_color = ColorSpec::Rgb([200, 180, 20]);
    let mut tool_settings = PerToolDrawingSettings::new(pen_color.to_color(), 3.0);
    tool_settings.marker.color = marker_color.to_color();
    tool_settings.marker.thickness = 22.0;
    config.presets.set_slot(
        1,
        Some(ToolPresetConfig {
            name: Some("Profile".to_string()),
            tool: Tool::Pen,
            color: pen_color.clone(),
            size: 3.0,
            tool_settings: Some(PresetToolStatesConfig::from_runtime(&tool_settings, 18.0)),
            eraser_kind: None,
            eraser_mode: None,
            marker_opacity: None,
            fill_enabled: None,
            fill_color: None,
            font_size: None,
            text_background_enabled: None,
            arrow_length: None,
            arrow_angle: None,
            arrow_head_at_end: None,
            polygon_sides: None,
            show_status_bar: None,
            drag_tools: None,
        }),
    );

    let mut draft = ConfigDraft::from_config(&config);
    draft
        .presets
        .slot_mut(1)
        .expect("slot")
        .set_tool(ToolOption::Marker);

    let round_trip = draft
        .to_config(&config)
        .expect("expected config to round trip");
    let preset = round_trip.presets.slot(1).expect("preset");
    let settings = preset.tool_settings.as_ref().expect("tool settings");

    assert_eq!(preset.tool, Tool::Marker);
    assert_eq!(preset.color, marker_color);
    assert_eq!(preset.size, 22.0);
    assert_eq!(settings.pen.color, pen_color);
    assert_eq!(settings.pen.size, 3.0);
    assert_eq!(settings.marker.color, marker_color);
    assert_eq!(settings.marker.size, 22.0);
}

#[test]
fn preset_visible_edits_update_selected_tool_profile_only() {
    let mut config = Config::default();
    config.presets.slot_count = 3;
    let pen_color = ColorSpec::Rgb([10, 20, 30]);
    let line_color = ColorSpec::Rgb([40, 50, 60]);
    let marker_color = ColorSpec::Rgb([200, 180, 20]);
    let updated_marker_color = ColorSpec::Rgb([12, 34, 56]);
    let mut tool_settings = PerToolDrawingSettings::new(pen_color.to_color(), 3.0);
    tool_settings.line.color = line_color.to_color();
    tool_settings.line.thickness = 9.0;
    tool_settings.marker.color = marker_color.to_color();
    tool_settings.marker.thickness = 22.0;
    config.presets.set_slot(
        1,
        Some(ToolPresetConfig {
            name: Some("Profile".to_string()),
            tool: Tool::Marker,
            color: marker_color,
            size: 22.0,
            tool_settings: Some(PresetToolStatesConfig::from_runtime(&tool_settings, 18.0)),
            eraser_kind: None,
            eraser_mode: None,
            marker_opacity: None,
            fill_enabled: None,
            fill_color: None,
            font_size: None,
            text_background_enabled: None,
            arrow_length: None,
            arrow_angle: None,
            arrow_head_at_end: None,
            polygon_sides: None,
            show_status_bar: None,
            drag_tools: None,
        }),
    );

    let mut draft = ConfigDraft::from_config(&config);
    let slot = draft.presets.slot_mut(1).expect("slot");
    slot.color = ColorInput::from_color(&updated_marker_color);
    slot.size = "28".to_string();

    let round_trip = draft
        .to_config(&config)
        .expect("expected config to round trip");
    let preset = round_trip.presets.slot(1).expect("preset");
    let settings = preset.tool_settings.as_ref().expect("tool settings");

    assert_eq!(preset.tool, Tool::Marker);
    assert_eq!(preset.color, updated_marker_color);
    assert_eq!(preset.size, 28.0);
    assert_eq!(settings.pen.color, pen_color);
    assert_eq!(settings.pen.size, 3.0);
    assert_eq!(settings.line.color, line_color);
    assert_eq!(settings.line.size, 9.0);
    assert_eq!(settings.marker.color, updated_marker_color);
    assert_eq!(settings.marker.size, 28.0);
    assert_eq!(settings.eraser_size, 18.0);
}

#[test]
fn config_draft_round_trips_drag_tool_mapping() {
    let mut config = Config::default();
    config.drawing.drag_tool = DragBindableTool::Arrow;
    config.drawing.shift_drag_tool = DragBindableTool::Eraser;
    config.drawing.ctrl_drag_tool = DragBindableTool::Pen;
    config.drawing.ctrl_shift_drag_tool = DragBindableTool::Rect;
    config.drawing.tab_drag_tool = DragBindableTool::Ellipse;
    let mut drag_tools = config.drawing.effective_drag_tools();
    drag_tools.right.drag_tool = DragTool::Pen;
    drag_tools.right.drag_color = Some(ColorSpec::Name("blue".to_string()));
    drag_tools.middle.drag_tool = DragTool::Eraser;
    config.drawing.drag_tools = Some(drag_tools.clone());

    let draft = ConfigDraft::from_config(&config);
    assert_eq!(draft.drawing_drag_tool, ToolOption::Arrow);
    assert_eq!(draft.drawing_shift_drag_tool, ToolOption::Eraser);
    assert_eq!(draft.drawing_ctrl_drag_tool, ToolOption::Pen);
    assert_eq!(draft.drawing_ctrl_shift_drag_tool, ToolOption::Rect);
    assert_eq!(draft.drawing_tab_drag_tool, ToolOption::Ellipse);

    let round_trip = draft
        .to_config(&config)
        .expect("expected config to round trip");
    assert_eq!(round_trip.drawing.drag_tool, config.drawing.drag_tool);
    assert_eq!(
        round_trip.drawing.shift_drag_tool,
        config.drawing.shift_drag_tool
    );
    assert_eq!(
        round_trip.drawing.ctrl_drag_tool,
        config.drawing.ctrl_drag_tool
    );
    assert_eq!(
        round_trip.drawing.ctrl_shift_drag_tool,
        config.drawing.ctrl_shift_drag_tool
    );
    assert_eq!(
        round_trip.drawing.tab_drag_tool,
        config.drawing.tab_drag_tool
    );
    assert_eq!(round_trip.drawing.drag_tools, Some(drag_tools));
}

#[test]
fn config_draft_round_trips_polygon_sides() {
    let mut config = Config::default();
    config.drawing.polygon_sides = 8;

    let draft = ConfigDraft::from_config(&config);
    assert_eq!(draft.drawing_polygon_sides, "8");

    let round_trip = draft
        .to_config(&config)
        .expect("expected config to round trip");
    assert_eq!(round_trip.drawing.polygon_sides, 8);
}

#[test]
fn config_draft_round_trips_xdg_focus_loss_behavior() {
    let mut config = Config::default();
    config.ui.xdg_focus_loss_behavior = XdgFocusLossBehavior::Stay;

    let draft = ConfigDraft::from_config(&config);
    assert!(draft.ui_xdg_keep_on_focus_loss);

    let round_trip = draft
        .to_config(&config)
        .expect("expected config to round trip");
    assert_eq!(
        round_trip.ui.xdg_focus_loss_behavior,
        XdgFocusLossBehavior::Stay
    );
}

#[test]
fn config_draft_round_trips_ui_theme() {
    let mut config = Config::default();
    config.ui.theme = UiTheme::Light;

    let draft = ConfigDraft::from_config(&config);
    assert_eq!(draft.ui_theme, UiThemeOption::Light);

    let round_trip = draft
        .to_config(&config)
        .expect("expected config to round trip");
    assert_eq!(round_trip.ui.theme, UiTheme::Light);
}

#[test]
fn config_draft_round_trips_ui_reduced_motion() {
    let mut config = Config::default();
    config.ui.reduced_motion = ReducedMotion::On;

    let draft = ConfigDraft::from_config(&config);
    assert_eq!(draft.ui_reduced_motion, ReducedMotionOption::On);

    let round_trip = draft
        .to_config(&config)
        .expect("expected config to round trip");
    assert_eq!(round_trip.ui.reduced_motion, ReducedMotion::On);
}

#[test]
fn config_draft_round_trips_ui_language() {
    for (config_value, option) in [
        (Language::Auto, LanguageOption::Auto),
        (Language::English, LanguageOption::English),
        (
            Language::SimplifiedChinese,
            LanguageOption::SimplifiedChinese,
        ),
    ] {
        let mut config = Config::default();
        config.ui.language = config_value;

        let draft = ConfigDraft::from_config(&config);
        assert_eq!(draft.ui_language, option);

        let round_trip = draft
            .to_config(&config)
            .expect("expected config to round trip");
        assert_eq!(round_trip.ui.language, config_value);
    }
}

#[test]
fn config_draft_ui_language_defaults_to_auto_when_key_missing() {
    let temp = test_temp::tempdir().expect("create temp directory");

    let missing = temp.path().join("missing-language.toml");
    fs::write(&missing, "[ui]\ntheme = \"dark\"\n").expect("write config without language");
    let document = ConfigDocument::load_from_path(&missing).expect("load config without language");
    assert_eq!(document.config().ui.language, Language::Auto);
    assert_eq!(
        ConfigDraft::from_config(document.config()).ui_language,
        LanguageOption::Auto
    );
}

/// The configurator loads through the editing path, so an out-of-vocabulary
/// language holds its default and is reported as an unreadable entry instead
/// of reaching the draft as a silently rewritten value.
#[test]
fn config_document_salvages_unknown_ui_language_to_auto() {
    let temp = test_temp::tempdir().expect("create temp directory");

    let unknown = temp.path().join("unknown-language.toml");
    fs::write(&unknown, "[ui]\nlanguage = \"fr\"\n").expect("write unknown language");

    let (document, warning) = ConfigDocument::load_for_editing_from_path(&unknown)
        .expect("expected the editing load to salvage the unknown language");
    assert!(warning.is_some(), "expected a salvage warning");
    assert_eq!(document.config().ui.language, Language::Auto);
    assert!(
        document
            .section_errors()
            .iter()
            .any(|entry| entry.section == "ui.language"),
        "expected ui.language in {:?}",
        document.section_errors()
    );
    assert_eq!(
        ConfigDraft::from_config(document.config()).ui_language,
        LanguageOption::Auto
    );
}

#[test]
fn config_draft_round_trips_ui_toolbar_idle_fade() {
    let mut config = Config::default();
    config.ui.toolbar.idle_fade = false;

    let draft = ConfigDraft::from_config(&config);
    assert!(!draft.ui_toolbar_idle_fade);

    let round_trip = draft
        .to_config(&config)
        .expect("expected config to round trip");
    assert!(!round_trip.ui.toolbar.idle_fade);
}

/// The revision is provenance for a review the user went through, so a draft
/// that never applied a migration must not stamp one on an old file.
#[test]
fn config_draft_keeps_the_documents_revision_until_a_migration_is_applied() {
    let mut base = Config::default();
    base.config_revision = 0;

    let mut draft = ConfigDraft::from_config(&base);
    assert_eq!(draft.config_revision, None);

    let untouched = draft
        .to_config(&base)
        .expect("expected config to round trip");
    assert_eq!(untouched.config_revision, 0);

    draft.config_revision = Some(config::CURRENT_CONFIG_REVISION);
    let migrated = draft
        .to_config(&base)
        .expect("expected config to round trip");
    assert_eq!(migrated.config_revision, config::CURRENT_CONFIG_REVISION);
}

#[test]
fn config_draft_preserves_tray_icon_style() {
    let mut config = Config::default();
    config.tray.icon_style = TrayIconStyle::Colored;

    let draft = ConfigDraft::from_config(&config);
    let round_trip = draft
        .to_config(&config)
        .expect("expected config to round trip");

    assert_eq!(round_trip.tray.icon_style, TrayIconStyle::Colored);
}

#[test]
fn compiled_defaults_are_not_shown_as_authored_keybindings() {
    let draft = ConfigDraft::from_config(&Config::default());
    assert!(
        !draft.keybindings.is_authored(KeybindingField::Undo),
        "Config::default() is AllExplicit for validation, not for UI source badges"
    );
}

#[test]
fn config_draft_numeric_policy_accepts_bounds_and_rejects_invalid_values() {
    let config = Config::default();
    for (length, angle, radius, outline, duration) in [
        ("5", "15", "16", "1", "150"),
        ("50", "60", "160", "12", "1500"),
    ] {
        let mut draft = ConfigDraft::from_config(&config);
        draft.arrow_length = length.into();
        draft.arrow_angle = angle.into();
        draft.click_highlight_radius = radius.into();
        draft.click_highlight_outline_thickness = outline.into();
        draft.click_highlight_duration_ms = duration.into();
        let converted = draft.to_config(&config).unwrap();
        assert!(converted.validate_for_save().is_ok());
    }

    for (length, angle, radius, outline, duration) in [
        ("4.9", "14.9", "15.9", "0.9", "149"),
        ("50.1", "60.1", "160.1", "12.1", "1501"),
        ("NaN", "NaN", "NaN", "NaN", "NaN"),
        ("inf", "inf", "inf", "inf", "inf"),
        ("-inf", "-inf", "-inf", "-inf", "-inf"),
    ] {
        let mut draft = ConfigDraft::from_config(&config);
        draft.arrow_length = length.into();
        draft.arrow_angle = angle.into();
        draft.click_highlight_radius = radius.into();
        draft.click_highlight_outline_thickness = outline.into();
        draft.click_highlight_duration_ms = duration.into();
        let errors = draft.to_config(&config).unwrap_err();
        for field in [
            "arrow.length",
            "arrow.angle_degrees",
            "ui.click_highlight.radius",
            "ui.click_highlight.outline_thickness",
            "ui.click_highlight.duration_ms",
        ] {
            assert!(
                errors.iter().any(|error| error.field == field),
                "{field} for {radius}"
            );
        }
        assert_eq!(draft.click_highlight_radius, radius);
    }
}

#[test]
fn keeping_light_drawings_round_trips_through_the_editable_draft() {
    let config = Config::default();
    assert!(!config.ui.keep_light_overlays_on_all_outputs);
    let mut draft = ConfigDraft::from_config(&config);
    draft.set_toggle(ToggleField::UiKeepLightOverlaysOnAllOutputs, true);
    let saved = draft.to_config(&config).unwrap();
    assert!(saved.ui.keep_light_overlays_on_all_outputs);
    let temp = test_temp::tempdir().unwrap();
    let path = temp.path().join("config.toml");
    let document = ConfigDocument::load_from_path(&path).unwrap();
    document.save_with_backup(saved.clone()).unwrap();
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .contains("keep_light_overlays_on_all_outputs = true"),
        "the checkbox saves the documented config key"
    );
    let reloaded = ConfigDocument::load_from_path(&path).unwrap();
    assert!(reloaded.config().ui.keep_light_overlays_on_all_outputs);
    assert!(ConfigDraft::from_config(&saved).ui_keep_light_overlays_on_all_outputs);
}
