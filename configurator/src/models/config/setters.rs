use wayscriber::config;

use super::super::fields::{
    DragColorOption, DragMouseButton, DragToolField, DragToolOption, FontStyleOption,
    FontWeightOption, OverrideOption, QuadField, TextField, ToggleField, ToolbarLayoutModeOption,
    ToolbarOverrideField,
};
use super::draft::ConfigDraft;
use wayscriber::config::{
    PerformanceFieldId, ToolbarItemId, ToolbarItemOrderGroup, ToolbarSectionFlag,
    section_flag_for_item, set_section_visibility,
};

impl ConfigDraft {
    pub fn apply_toolbar_layout_mode(&mut self, mode: ToolbarLayoutModeOption) {
        self.ui_toolbar_layout_mode = mode;
        // Modes are non-destructive presets: resolve the section booleans
        // against explicit item overrides so a mode change in the
        // configurator matches the overlay's behavior.
        self.refresh_toolbar_section_visibility();
    }

    fn refresh_toolbar_section_visibility(&mut self) {
        let visibility = config::resolve_section_visibility(
            self.ui_toolbar_layout_mode.to_mode(),
            &self.ui_toolbar_mode_overrides.to_config(),
            &self.ui_toolbar_items.resolved(),
        );
        self.ui_toolbar_show_actions_section = visibility.show_actions_section;
        self.ui_toolbar_show_actions_advanced = visibility.show_actions_advanced;
        self.ui_toolbar_show_zoom_actions = visibility.show_zoom_actions;
        self.ui_toolbar_show_pages_section = visibility.show_pages_section;
        self.ui_toolbar_show_boards_section = visibility.show_boards_section;
        self.ui_toolbar_show_presets = visibility.show_presets;
        self.ui_toolbar_show_step_section = visibility.show_step_section;
        self.ui_toolbar_show_text_controls = visibility.show_text_controls;
    }

    fn set_toolbar_section_visible(&mut self, flag: ToolbarSectionFlag, visible: bool) {
        set_section_visibility(&mut self.ui_toolbar_items, flag, visible);
        self.refresh_toolbar_section_visibility();
    }

    pub fn set_toolbar_override(
        &mut self,
        mode: ToolbarLayoutModeOption,
        field: ToolbarOverrideField,
        value: OverrideOption,
    ) {
        self.ui_toolbar_mode_overrides
            .for_mode_mut(mode)
            .set(field, value);
        self.refresh_toolbar_section_visibility();
    }

    pub fn set_toolbar_item_visible(&mut self, id: ToolbarItemId, visible: bool) {
        self.ui_toolbar_items.set_hidden(id, !visible);
        if section_flag_for_item(id).is_some() {
            self.refresh_toolbar_section_visibility();
        }
    }

    pub fn move_toolbar_item(
        &mut self,
        group: ToolbarItemOrderGroup,
        id: ToolbarItemId,
        delta: isize,
    ) {
        self.ui_toolbar_items.move_item_by(group, id, delta);
    }

    pub fn reset_toolbar_item_order(&mut self, group: ToolbarItemOrderGroup) {
        self.ui_toolbar_items.reset_known_order_to_defaults(group);
    }

    pub fn set_mouse_drag_tool(
        &mut self,
        button: DragMouseButton,
        field: DragToolField,
        value: DragToolOption,
    ) {
        let value = supported_drag_tool_option(button, field, value);
        let button_config = match button {
            DragMouseButton::Left => &mut self.drawing_drag_tools.left,
            DragMouseButton::Right => &mut self.drawing_drag_tools.right,
            DragMouseButton::Middle => &mut self.drawing_drag_tools.middle,
        };
        match field {
            DragToolField::Drag => button_config.drag_tool = value.to_drag_tool(),
            DragToolField::ShiftDrag => button_config.shift_drag_tool = value.to_drag_tool(),
            DragToolField::CtrlDrag => button_config.ctrl_drag_tool = value.to_drag_tool(),
            DragToolField::CtrlShiftDrag => {
                button_config.ctrl_shift_drag_tool = value.to_drag_tool();
            }
            DragToolField::TabDrag => button_config.tab_drag_tool = value.to_drag_tool(),
        }

        if button == DragMouseButton::Left {
            match field {
                DragToolField::Drag => {
                    if let Some(tool) = value.to_tool_option() {
                        self.drawing_drag_tool = tool;
                    }
                }
                DragToolField::ShiftDrag => {
                    if let Some(tool) = value.to_tool_option() {
                        self.drawing_shift_drag_tool = tool;
                    }
                }
                DragToolField::CtrlDrag => {
                    if let Some(tool) = value.to_tool_option() {
                        self.drawing_ctrl_drag_tool = tool;
                    }
                }
                DragToolField::CtrlShiftDrag => {
                    if let Some(tool) = value.to_tool_option() {
                        self.drawing_ctrl_shift_drag_tool = tool;
                    }
                }
                DragToolField::TabDrag => {
                    if let Some(tool) = value.to_tool_option() {
                        self.drawing_tab_drag_tool = tool;
                    }
                }
            }
        }
    }

    pub fn set_mouse_drag_color(
        &mut self,
        button: DragMouseButton,
        field: DragToolField,
        value: DragColorOption,
    ) {
        let button_config = match button {
            DragMouseButton::Left => &mut self.drawing_drag_tools.left,
            DragMouseButton::Right => &mut self.drawing_drag_tools.right,
            DragMouseButton::Middle => &mut self.drawing_drag_tools.middle,
        };
        let color_slot = match field {
            DragToolField::Drag => &mut button_config.drag_color,
            DragToolField::ShiftDrag => &mut button_config.shift_drag_color,
            DragToolField::CtrlDrag => &mut button_config.ctrl_drag_color,
            DragToolField::CtrlShiftDrag => &mut button_config.ctrl_shift_drag_color,
            DragToolField::TabDrag => &mut button_config.tab_drag_color,
        };
        let existing = color_slot.clone();
        *color_slot = value.to_color_spec(existing);
    }

    pub fn set_toggle(&mut self, field: ToggleField, value: bool) {
        match field {
            ToggleField::DrawingShareToolColor => {
                self.drawing_share_tool_color = value;
            }
            ToggleField::DrawingTextBackground => {
                self.drawing_text_background_enabled = value;
            }
            ToggleField::DrawingTextHalo => {
                self.drawing_text_halo_enabled = value;
            }
            ToggleField::DrawingFillEnabled => {
                self.drawing_default_fill_enabled = value;
            }
            ToggleField::DrawingShapeRecognitionGridSnap => {
                self.drawing_shape_recognition_grid_snap = value;
            }
            ToggleField::DrawingShapeRecognitionFeedback => {
                self.drawing_shape_recognition_feedback = value;
            }
            ToggleField::PerformanceVsync => {
                self.set_performance_bool(PerformanceFieldId::EnableVsync, value);
            }
            ToggleField::UiShowStatusBar => self.ui_show_status_bar = value,
            ToggleField::UiStatusBarInteractive => self.ui_status_bar_interactive = value,
            ToggleField::UiActiveOutputBadge => self.ui_active_output_badge = value,
            ToggleField::UiActiveOutputBadgeAlways => self.ui_active_output_badge_always = value,
            ToggleField::UiShowStatusSelectionInfo => {
                self.ui_show_status_selection_info = value;
            }
            ToggleField::UiShowStatusColor => self.ui_show_status_color = value,
            ToggleField::UiShowStatusTool => self.ui_show_status_tool = value,
            ToggleField::UiShowStatusSize => self.ui_show_status_size = value,
            ToggleField::UiShowStatusContextIndicators => {
                self.ui_show_status_context_indicators = value;
            }
            ToggleField::UiShowStatusHelp => self.ui_show_status_help = value,
            ToggleField::UiShowStatusAbout => self.ui_show_status_about = value,
            ToggleField::UiShowFrozenBadge => self.ui_show_frozen_badge = value,
            ToggleField::UiShowCapabilitiesWarning => self.ui_show_capabilities_warning = value,
            ToggleField::UiShowOnboardingHints => self.ui_show_onboarding_hints = value,
            ToggleField::UiShowShapeSizeReadout => self.ui_show_shape_size_readout = value,
            ToggleField::UiScrollPassthrough => self.ui_scroll_passthrough = value,
            ToggleField::UiShowStatusBoardBadge => self.ui_show_status_board_badge = value,
            ToggleField::UiShowStatusPageBadge => self.ui_show_status_page_badge = value,
            ToggleField::UiShowToolbarHint => self.ui_show_toolbar_hint = value,
            ToggleField::UiShowFloatingBadge => self.ui_show_floating_badge = value,
            ToggleField::UiToolbarShowZoomChip => self.ui_toolbar_show_zoom_chip = value,
            ToggleField::UiShowPageBadgeWithStatusBar => {
                self.ui_show_page_badge_with_status_bar = value;
            }
            ToggleField::UiHelpOverlayContextFilter => self.help_context_filter = value,
            ToggleField::UiKeepLightOverlaysOnAllOutputs => {
                self.ui_keep_light_overlays_on_all_outputs = value;
            }
            ToggleField::UiShowLightModeToasts => self.ui_show_light_mode_toasts = value,
            ToggleField::UiContextMenuEnabled => self.ui_context_menu_enabled = value,
            ToggleField::UiXdgFullscreen => self.ui_xdg_fullscreen = value,
            ToggleField::UiXdgKeepOnFocusLoss => self.ui_xdg_keep_on_focus_loss = value,
            ToggleField::UiToolbarTopPinned => self.ui_toolbar_top_pinned = value,
            ToggleField::UiToolbarUseIcons => self.ui_toolbar_use_icons = value,
            ToggleField::UiToolbarShowMoreColors => self.ui_toolbar_show_more_colors = value,
            ToggleField::UiToolbarPresetToasts => self.ui_toolbar_show_preset_toasts = value,
            ToggleField::UiToolbarIdleFade => self.ui_toolbar_idle_fade = value,
            ToggleField::UiToolbarShowPresets => {
                self.set_toolbar_section_visible(ToolbarSectionFlag::Presets, value);
            }
            ToggleField::UiToolbarShowActionsSection => {
                self.set_toolbar_section_visible(ToolbarSectionFlag::Actions, value);
            }
            ToggleField::UiToolbarShowActionsAdvanced => {
                self.set_toolbar_section_visible(ToolbarSectionFlag::ActionsAdvanced, value);
            }
            ToggleField::UiToolbarShowZoomActions => {
                self.set_toolbar_section_visible(ToolbarSectionFlag::ZoomActions, value);
            }
            ToggleField::UiToolbarShowPagesSection => {
                self.set_toolbar_section_visible(ToolbarSectionFlag::Pages, value);
            }
            ToggleField::UiToolbarShowBoardsSection => {
                self.set_toolbar_section_visible(ToolbarSectionFlag::Boards, value);
            }
            ToggleField::UiToolbarShowStepSection => {
                self.set_toolbar_section_visible(ToolbarSectionFlag::StepSection, value);
            }
            ToggleField::UiToolbarShowTextControls => {
                self.set_toolbar_section_visible(ToolbarSectionFlag::TextControls, value);
            }
            ToggleField::UiToolbarShowDelaySliders => {
                self.ui_toolbar_show_delay_sliders = value;
            }
            ToggleField::UiToolbarShowMarkerOpacitySection => {
                self.ui_toolbar_show_marker_opacity_section = value;
            }
            ToggleField::UiToolbarShowToolPreview => {
                self.ui_toolbar_show_tool_preview = value;
            }
            ToggleField::UiToolbarForceInline => {
                self.ui_toolbar_force_inline = value;
            }
            ToggleField::UiClickHighlightEnabled => self.click_highlight_enabled = value,
            ToggleField::UiClickHighlightShowOnHighlightTool => {
                self.click_highlight_show_on_highlight_tool = value;
            }
            ToggleField::UiClickHighlightUsePenColor => self.click_highlight_use_pen_color = value,
            ToggleField::UiClickHighlightForceInLightMode => {
                self.click_highlight_force_in_light_mode = value;
            }
            ToggleField::UiInputHudEnabled => self.input_hud_enabled = value,
            ToggleField::UiInputHudShowMouse => self.input_hud_show_mouse = value,
            ToggleField::UiInputHudShowBareModifiers => {
                self.input_hud_show_bare_modifiers = value;
            }
            ToggleField::UiInputHudCombineRepeats => self.input_hud_combine_repeats = value,
            ToggleField::PresenterHideStatusBar => self.presenter_hide_status_bar = value,
            ToggleField::PresenterHideToolbars => self.presenter_hide_toolbars = value,
            ToggleField::PresenterHideToolPreview => self.presenter_hide_tool_preview = value,
            ToggleField::PresenterCloseHelpOverlay => self.presenter_close_help_overlay = value,
            ToggleField::PresenterEnableClickHighlight => {
                self.presenter_enable_click_highlight = value;
            }
            ToggleField::PresenterEnableInputHud => self.presenter_enable_input_hud = value,
            ToggleField::PresenterShowToast => self.presenter_show_toast = value,
            ToggleField::BoardsAutoCreate => self.boards.auto_create = value,
            ToggleField::BoardsShowBadge => self.boards.show_board_badge = value,
            ToggleField::BoardsPersistCustomizations => {
                self.boards.persist_customizations = value;
            }
            ToggleField::CaptureEnabled => self.capture.enabled = value,
            ToggleField::CaptureCopyToClipboard => self.capture.copy_to_clipboard = value,
            ToggleField::CaptureIncludeDrawings => self.capture.include_drawings = value,
            ToggleField::CaptureExitAfter => self.capture.exit_after = value,
            ToggleField::CaptureRegionShowSizeReadout => {
                self.capture.region_show_size_readout = value;
            }
            ToggleField::CaptureRegionShowLoupe => self.capture.region_show_loupe = value,
            ToggleField::CaptureRegionShowLegend => self.capture.region_show_legend = value,
            ToggleField::ExportPdfLabelsEnabled => self.export_pdf_labels_enabled = value,
            ToggleField::ExportPdfLabelBackgroundEnabled => {
                self.export_pdf_label_background_enabled = value;
            }
            ToggleField::SessionPersistTransparent => {
                self.session_persist_transparent = value;
            }
            ToggleField::SessionPersistWhiteboard => {
                self.session_persist_whiteboard = value;
            }
            ToggleField::SessionPersistBlackboard => {
                self.session_persist_blackboard = value;
            }
            ToggleField::SessionPersistHistory => {
                self.session_persist_history = value;
            }
            ToggleField::SessionRestoreToolState => {
                self.session_restore_tool_state = value;
            }
            ToggleField::SessionPerOutput => {
                self.session_per_output = value;
            }
            ToggleField::SessionAutosaveEnabled => {
                self.session_autosave_enabled = value;
            }
            ToggleField::HistoryCustomSectionEnabled => {
                self.history.custom_section_enabled = value;
            }
            ToggleField::ArrowHeadAtEnd => {
                self.arrow_head_at_end = value;
            }
            #[cfg(feature = "tablet-input")]
            ToggleField::TabletEnabled => self.tablet_enabled = value,
            #[cfg(feature = "tablet-input")]
            ToggleField::TabletPressureEnabled => self.tablet_pressure_enabled = value,
            #[cfg(feature = "tablet-input")]
            ToggleField::TabletAutoEraserSwitch => self.tablet_auto_eraser_switch = value,
        }
    }

    pub fn set_text(&mut self, field: TextField, value: String) {
        match field {
            TextField::DrawingColorName => {
                self.drawing_color.name = value;
                self.drawing_color.update_named_from_current();
            }
            TextField::QuickColorLabel(index) => {
                if let Some(entry) = self.drawing_quick_colors.get_mut(index) {
                    entry.label = value;
                }
            }
            TextField::QuickColorName(index) => {
                if let Some(entry) = self.drawing_quick_colors.get_mut(index) {
                    entry.color.name = value;
                    entry.color.update_named_from_current();
                }
            }
            TextField::DrawingThickness => self.drawing_default_thickness = value,
            TextField::DrawingEraserSize => self.drawing_default_eraser_size = value,
            TextField::DrawingFontSize => self.drawing_default_font_size = value,
            TextField::DrawingPolygonSides => self.drawing_polygon_sides = value,
            TextField::DrawingMarkerOpacity => self.drawing_marker_opacity = value,
            TextField::DrawingPenSmoothing => self.drawing_pen_smoothing = value,
            TextField::DrawingShapeRecognitionSensitivity => {
                self.drawing_shape_recognition_sensitivity = value;
            }
            TextField::DrawingFontFamily => self.drawing_font_family = value,
            TextField::DrawingFontWeight => {
                self.drawing_font_weight = value;
                self.drawing_font_weight_option = FontWeightOption::Custom;
            }
            TextField::DrawingFontStyle => {
                self.drawing_font_style = value;
                self.drawing_font_style_option = FontStyleOption::Custom;
            }
            TextField::DrawingHitTestTolerance => self.drawing_hit_test_tolerance = value,
            TextField::DrawingHitTestThreshold => self.drawing_hit_test_linear_threshold = value,
            TextField::DrawingUndoStackLimit => self.drawing_undo_stack_limit = value,
            TextField::ArrowLength => self.arrow_length = value,
            TextField::LaserWidth => self.laser_width = value,
            TextField::LaserHoldMs => self.laser_hold_ms = value,
            TextField::LaserFadeMs => self.laser_fade_ms = value,
            TextField::ArrowAngle => self.arrow_angle = value,
            TextField::PerformanceMaxFpsNoVsync => {
                self.set_performance_text(PerformanceFieldId::MaxFpsNoVsync, value);
            }
            TextField::PerformanceUiAnimationFps => {
                self.set_performance_text(PerformanceFieldId::UiAnimationFps, value);
            }
            TextField::HistoryUndoAllDelayMs => self.history.undo_all_delay_ms = value,
            TextField::HistoryRedoAllDelayMs => self.history.redo_all_delay_ms = value,
            TextField::HistoryCustomUndoDelayMs => self.history.custom_undo_delay_ms = value,
            TextField::HistoryCustomRedoDelayMs => self.history.custom_redo_delay_ms = value,
            TextField::HistoryCustomUndoSteps => self.history.custom_undo_steps = value,
            TextField::HistoryCustomRedoSteps => self.history.custom_redo_steps = value,
            TextField::UiPreferredOutput => self.ui_preferred_output = value,
            TextField::StatusFontSize => self.status_font_size = value,
            TextField::StatusPadding => self.status_padding = value,
            TextField::StatusDotRadius => self.status_dot_radius = value,
            TextField::HighlightRadius => self.click_highlight_radius = value,
            TextField::HighlightOutlineThickness => self.click_highlight_outline_thickness = value,
            TextField::HighlightDurationMs => self.click_highlight_duration_ms = value,
            TextField::InputHudDisplayMs => self.input_hud_display_ms = value,
            TextField::InputHudFadeMs => self.input_hud_fade_ms = value,
            TextField::InputHudMaxEntries => self.input_hud_max_entries = value,
            TextField::InputHudFontSize => self.input_hud_font_size = value,
            TextField::HelpFontFamily => self.help_font_family = value,
            TextField::HelpFontSize => self.help_font_size = value,
            TextField::HelpLineHeight => self.help_line_height = value,
            TextField::HelpPadding => self.help_padding = value,
            TextField::HelpBorderWidth => self.help_border_width = value,
            TextField::UiCommandPaletteToastDurationMs => {
                self.ui_command_palette_toast_duration_ms = value;
            }
            TextField::CaptureSaveDirectory => self.capture.save_directory = value,
            TextField::CaptureFilename => self.capture.filename_template = value,
            TextField::CaptureFormat => self.capture.format = value,
            TextField::CaptureOcrLanguages => self.capture.ocr_languages = value,
            TextField::ExportPdfFilenameTemplate => self.export_pdf_filename_template = value,
            TextField::ExportPdfAllBoardsFilenameTemplate => {
                self.export_pdf_all_boards_filename_template = value;
            }
            TextField::ExportPdfCustomWidth => self.export_pdf_custom_width = value,
            TextField::ExportPdfCustomHeight => self.export_pdf_custom_height = value,
            TextField::ExportPdfContentSourcePadding => {
                self.export_pdf_content_source_padding = value;
            }
            TextField::ExportPdfLabelTemplate => self.export_pdf_label_template = value,
            TextField::ExportPdfLabelFontFamily => self.export_pdf_label_font_family = value,
            TextField::ExportPdfLabelFontSize => self.export_pdf_label_font_size = value,
            TextField::ExportPdfLabelMargin => self.export_pdf_label_margin = value,
            TextField::ExportPdfLabelPaddingX => self.export_pdf_label_padding_x = value,
            TextField::ExportPdfLabelPaddingY => self.export_pdf_label_padding_y = value,
            TextField::ToolbarTopOffset => self.ui_toolbar_top_offset = value,
            TextField::ToolbarTopOffsetY => self.ui_toolbar_top_offset_y = value,
            TextField::BoardsMaxCount => self.boards.max_count = value,
            TextField::SessionCustomDirectory => self.session_custom_directory = value,
            TextField::SessionMaxShapesPerFrame => self.session_max_shapes_per_frame = value,
            TextField::SessionMaxFileSizeMb => self.session_max_file_size_mb = value,
            TextField::SessionAutoCompressThresholdKb => {
                self.session_auto_compress_threshold_kb = value;
            }
            TextField::SessionMaxPersistedUndoDepth => {
                self.session_max_persisted_undo_depth = value;
            }
            TextField::SessionBackupRetention => self.session_backup_retention = value,
            TextField::SessionAutosaveIdleMs => self.session_autosave_idle_ms = value,
            TextField::SessionAutosaveIntervalMs => self.session_autosave_interval_ms = value,
            TextField::SessionAutosaveFailureBackoffMs => {
                self.session_autosave_failure_backoff_ms = value;
            }
            #[cfg(feature = "tablet-input")]
            TextField::TabletMinThickness => self.tablet_min_thickness = value,
            #[cfg(feature = "tablet-input")]
            TextField::TabletMaxThickness => self.tablet_max_thickness = value,
            #[cfg(feature = "tablet-input")]
            TextField::TabletPressureVariationThreshold => {
                self.tablet_pressure_variation_threshold = value;
            }
            #[cfg(feature = "tablet-input")]
            TextField::TabletPressureScaleStep => self.tablet_pressure_thickness_scale_step = value,
        }
    }

    pub fn set_quad(&mut self, field: QuadField, index: usize, value: String) {
        match field {
            QuadField::StatusBarBg => self.status_bar_bg_color.set_component(index, value),
            QuadField::StatusBarText => self.status_bar_text_color.set_component(index, value),
            QuadField::HelpBg => self.help_bg_color.set_component(index, value),
            QuadField::HelpBorder => self.help_border_color.set_component(index, value),
            QuadField::HelpText => self.help_text_color.set_component(index, value),
            QuadField::HighlightFill => self.click_highlight_fill_color.set_component(index, value),
            QuadField::HighlightOutline => self
                .click_highlight_outline_color
                .set_component(index, value),
            QuadField::LaserColor => self.laser_color.set_component(index, value),
            QuadField::ExportPdfLabelText => {
                self.export_pdf_label_text_color.set_component(index, value);
            }
            QuadField::ExportPdfLabelBackground => self
                .export_pdf_label_background_color
                .set_component(index, value),
        }
    }
}

fn supported_drag_tool_option(
    button: DragMouseButton,
    field: DragToolField,
    value: DragToolOption,
) -> DragToolOption {
    match (button, value) {
        (DragMouseButton::Left, DragToolOption::Default) => match field {
            DragToolField::Drag => DragToolOption::Pen,
            DragToolField::ShiftDrag => DragToolOption::Line,
            DragToolField::CtrlDrag => DragToolOption::Rect,
            DragToolField::CtrlShiftDrag => DragToolOption::Arrow,
            DragToolField::TabDrag => DragToolOption::Ellipse,
        },
        _ => value,
    }
}
