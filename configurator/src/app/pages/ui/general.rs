use relm4::ComponentSender;

use wayscriber::i18n::tr;

use crate::messages::Message;
use crate::models::{
    LanguageOption, ReducedMotionOption, TabId, TextField, ToggleField, UiThemeOption,
};

use super::super::super::search::SearchArea;
use super::super::super::state::ConfiguratorApp;
use super::super::{BuiltPage, PageBuilder};
use super::options;

pub(super) fn build(sender: &ComponentSender<ConfiguratorApp>) -> BuiltPage {
    let (themes, theme_labels) = options(UiThemeOption::list(), |value| value.label());
    let (motions, motion_labels) = options(ReducedMotionOption::list(), |value| value.label());

    let mut page = PageBuilder::new(sender, TabId::Ui);
    page.group_in_area(tr("General UI"), SearchArea::UiGeneral)
        // First, with an icon and a title in every language: the way back
        // from an interface language the user cannot read.
        .icon_combo_row(
            LanguageOption::ROW_ICON,
            &LanguageOption::row_title(),
            tr("Previews here at once; Save keeps it. The overlay and the About window use it the next time they open, background mode after it restarts. \"Automatic\" follows your desktop locale."),
            options(LanguageOption::list(), |value| value.label()),
            |app| app.draft.ui_language,
            Message::UiLanguageChanged,
        )
        .combo_row(
            tr("Theme"),
            tr("\"Auto\" uses dark. \"Light\" supports the command palette, including shortcut editing and tooltips; other popups still use dark."),
            themes,
            &theme_labels,
            |app| app.draft.ui_theme,
            Message::UiThemeChanged,
        )
        .combo_row(
            tr("Reduced motion"),
            tr("\"On\" disables UI animations. \"Auto\" follows the system preference in a future release and keeps full motion for now."),
            motions,
            &motion_labels,
            |app| app.draft.ui_reduced_motion,
            Message::UiReducedMotionChanged,
        )
        .switch_row(
            tr("Keep light-mode drawings on other monitors"),
            tr("Leaves drawings visible and clicks passing through when the editor moves. In light mode, the daemon toggle moves the editor to the focused monitor instead of hiding it. Requires layer-shell, multi-monitor focus, and separate saved transparent sessions per output. Takes effect when the overlay next opens."),
            |app| app.draft.ui_keep_light_overlays_on_all_outputs,
            |value| Message::ToggleChanged(ToggleField::UiKeepLightOverlaysOnAllOutputs, value),
        )
        .switch_row(
            tr("Show light-mode toasts"),
            tr("Shows a toast when light mode starts or stops, or switches between drawing and passthrough. The warning that light mode is unsupported always appears."),
            |app| app.draft.ui_show_light_mode_toasts,
            |value| Message::ToggleChanged(ToggleField::UiShowLightModeToasts, value),
        )
        .entry_row(
            tr("Preferred output (GNOME fallback)"),
            |app| app.draft.ui_preferred_output.clone(),
            |value| Message::TextChanged(TextField::UiPreferredOutput, value),
        )
        .switch_row(
            tr("Use fullscreen xdg fallback"),
            tr("Applies to the GNOME xdg-shell fallback overlay."),
            |app| app.draft.ui_xdg_fullscreen,
            |value| Message::ToggleChanged(ToggleField::UiXdgFullscreen, value),
        )
        .switch_row(
            tr("Keep open on xdg focus loss"),
            "",
            |app| app.draft.ui_xdg_keep_on_focus_loss,
            |value| Message::ToggleChanged(ToggleField::UiXdgKeepOnFocusLoss, value),
        )
        .switch_row(
            tr("Enable context menu"),
            "",
            |app| app.draft.ui_context_menu_enabled,
            |value| Message::ToggleChanged(ToggleField::UiContextMenuEnabled, value),
        )
        .switch_row(
            tr("Show capabilities warning toast"),
            "",
            |app| app.draft.ui_show_capabilities_warning,
            |value| Message::ToggleChanged(ToggleField::UiShowCapabilitiesWarning, value),
        )
        .switch_row(
            tr("Show automatic guidance and tips"),
            tr("Controls first-run guidance, discovery tips, and shortcut coaching. Replay Tour still runs the first-run cards on request."),
            |app| app.draft.ui_show_onboarding_hints,
            |value| Message::ToggleChanged(ToggleField::UiShowOnboardingHints, value),
        )
        .switch_row(
            tr("Show shape size readout"),
            tr("Shows rectangle and ellipse preview dimensions in logical board pixels, and the shape Shape Pen has recognized. Separate from the region-capture size readout."),
            |app| app.draft.ui_show_shape_size_readout,
            |value| Message::ToggleChanged(ToggleField::UiShowShapeSizeReadout, value),
        )
        .switch_row(
            tr("Scroll the window below"),
            tr("Over a transparent board, the mouse wheel and touchpad scroll the window under the overlay instead of changing the stroke width. Alt+wheel still changes it."),
            |app| app.draft.ui_scroll_passthrough,
            |value| Message::ToggleChanged(ToggleField::UiScrollPassthrough, value),
        )
        .entry_row(
            tr("Command palette toast (ms)"),
            |app| app.draft.ui_command_palette_toast_duration_ms.clone(),
            |value| Message::TextChanged(TextField::UiCommandPaletteToastDurationMs, value),
        );

    page.finish()
}
