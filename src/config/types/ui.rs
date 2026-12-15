use crate::config::enums::{
    RadialMenuMouseBinding, ReducedMotion, StatusPosition, UiTheme, XdgFocusLossBehavior,
};
use crate::domain::Language;
use crate::env_vars::DESKTOP_ENV_KEYS;
use serde::{Deserialize, Serialize};
use std::env;

use super::{
    ClickHighlightConfig, ContextMenuUiConfig, HelpOverlayStyle, InputHudConfig, StatusBarItem,
    StatusBarStyle, ToolbarConfig,
};

/// UI display preferences.
///
/// Controls the visibility and positioning of on-screen UI elements.
#[cfg_attr(feature = "config-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiConfig {
    /// Overlay chrome theme: auto (default), dark, or light.
    /// `auto` currently resolves to dark chrome.
    #[serde(default)]
    pub theme: UiTheme,

    /// Reduced-motion preference: auto (default), on, or off.
    ///
    /// `on` disables UI animations. `auto` is reserved for a future
    /// desktop-portal query and currently behaves like `off` (full motion).
    #[serde(default)]
    pub reduced_motion: ReducedMotion,

    /// UI language: auto (default), en, or zh-CN.
    ///
    /// `auto` follows the desktop locale and falls back to English when that
    /// locale has no translation.
    #[serde(default)]
    pub language: Language,

    /// Show the status bar and its configured content
    #[serde(default = "default_show_status")]
    pub show_status_bar: bool,

    /// Allow clicking status bar segments to open their related surfaces.
    /// When false the status bar is display-only and clicks pass through to
    /// the canvas.
    #[serde(default = "default_status_bar_interactive")]
    pub status_bar_interactive: bool,

    /// Show selection dimensions in the status bar
    #[serde(default = "default_status_bar_item_visible")]
    pub show_status_selection_info: bool,

    /// Show the board label in the status bar
    #[serde(default = "default_show_status_board_badge")]
    pub show_status_board_badge: bool,

    /// Show the page counter in the status bar
    #[serde(default = "default_show_status_page_badge")]
    pub show_status_page_badge: bool,

    /// Show the active color dot in the status bar
    #[serde(default = "default_status_bar_item_visible")]
    pub show_status_color: bool,

    /// Show the active tool name in the status bar
    #[serde(default = "default_status_bar_item_visible")]
    pub show_status_tool: bool,

    /// Show the active tool size in the status bar
    #[serde(default = "default_status_bar_item_visible")]
    pub show_status_size: bool,

    /// Show transient text/highlight context indicators in the status bar
    #[serde(default = "default_status_bar_item_visible")]
    pub show_status_context_indicators: bool,

    /// Show a clickable status-bar hint chip (e.g. "F9 Toolbar") while every
    /// toolbar surface is hidden; disable if you run toolbar-less on purpose
    #[serde(default = "default_show_toolbar_hint")]
    pub show_toolbar_hint: bool,

    /// Show the help shortcut chip in the status bar
    #[serde(default = "default_status_bar_item_visible")]
    pub show_status_help: bool,

    /// Show the About/version chip in the status bar. Off by default; About
    /// stays one click away in the toolbar and the help overlay.
    #[serde(default = "default_show_status_about")]
    pub show_status_about: bool,

    /// Master visibility for the floating board/page badge; the
    /// `toggle_floating_badge` palette/keyboard action flips and persists it
    #[serde(default = "default_show_floating_badge")]
    pub show_floating_badge: bool,

    /// Show the board/page badge even when the status bar is visible
    /// (renamed from `show_page_badge_with_status_bar` for clarity)
    #[serde(
        default = "default_show_page_badge_with_status_bar",
        alias = "show_page_badge_with_status_bar"
    )]
    pub show_floating_badge_always: bool,

    /// Show the frozen-mode badge when frozen is active
    #[serde(default = "default_show_frozen_badge")]
    pub show_frozen_badge: bool,

    /// Status bar screen position (top-left, top-right, bottom-left, bottom-right)
    #[serde(default = "default_status_position")]
    pub status_bar_position: StatusPosition,

    /// Status bar styling options
    #[serde(default)]
    pub status_bar_style: StatusBarStyle,

    /// Help overlay styling options
    #[serde(default)]
    pub help_overlay_style: HelpOverlayStyle,

    /// Filter help overlay sections based on enabled features
    #[serde(default = "default_help_overlay_context_filter")]
    pub help_overlay_context_filter: bool,

    /// Show compositor capability warning toast on overlay start
    #[serde(default = "default_show_capabilities_warning")]
    pub show_capabilities_warning: bool,

    /// Show automatic first-run guidance, discovery tips, and shortcut coaching.
    /// Replay Tour still runs the first-run cards on request when this is disabled.
    #[serde(default = "default_show_onboarding_hints")]
    pub show_onboarding_hints: bool,

    /// Show rectangle and ellipse preview dimensions in logical board pixels,
    /// and the shape Shape Pen has recognized.
    #[serde(default = "default_show_shape_size_readout")]
    pub show_shape_size_readout: bool,

    /// Send the plain mouse wheel and touchpad scroll to the window under a
    /// transparent overlay instead of changing the stroke width; Alt+wheel
    /// still changes it. Needs `zwlr_virtual_pointer_manager_v1` or KWin's
    /// `org_kde_kwin_fake_input`.
    #[serde(default)]
    pub scroll_passthrough: bool,

    /// Preferred output name for the xdg-shell fallback overlay (GNOME).
    /// Falls back to last entered output or first available.
    #[serde(default)]
    pub preferred_output: Option<String>,

    /// Enable multi-monitor features on layer-shell compositors.
    ///
    /// When disabled, output-cycling actions are ignored and the overlay remains
    /// on the compositor-selected output.
    #[serde(default = "default_multi_monitor_enabled")]
    pub multi_monitor_enabled: bool,

    /// Keep drawing-only, click-through overlays on outputs left in light mode.
    /// Requires layer-shell and persisted, separate transparent output sessions.
    #[serde(default)]
    pub keep_light_overlays_on_all_outputs: bool,

    /// Show the Light Mode enter, exit, and drawing/passthrough switch toasts.
    /// The warning that Light Mode is unsupported is always shown.
    #[serde(default = "default_show_light_mode_toasts")]
    pub show_light_mode_toasts: bool,

    /// Show active output identity in the status bar. It appears only while
    /// two or more outputs are connected, unless `active_output_badge_always`
    /// is set.
    #[serde(default = "default_active_output_badge")]
    pub active_output_badge: bool,

    /// Show the active output in the status bar even with a single output.
    /// Has no effect while `active_output_badge` is off.
    #[serde(default)]
    pub active_output_badge_always: bool,

    /// Duration for command palette action toasts (ms)
    #[serde(default = "default_command_palette_toast_duration_ms")]
    pub command_palette_toast_duration_ms: u64,

    /// Use fullscreen for the xdg-shell fallback (GNOME). Disable if fullscreen
    /// produces an opaque background; maximized is used when false.
    #[serde(default = "default_xdg_fullscreen")]
    pub xdg_fullscreen: bool,

    /// Behavior when the xdg-shell fallback overlay loses keyboard focus.
    ///
    /// `exit` preserves legacy behavior; `stay` keeps the overlay open.
    #[serde(default = "default_xdg_focus_loss_behavior")]
    pub xdg_focus_loss_behavior: XdgFocusLossBehavior,

    /// Mouse button used to toggle the radial menu.
    #[serde(default = "default_radial_menu_mouse_binding")]
    pub radial_menu_mouse_binding: RadialMenuMouseBinding,

    /// Click highlight visual indicator settings
    #[serde(default)]
    pub click_highlight: ClickHighlightConfig,

    /// Input HUD (on-screen keystrokes and clicks) settings
    #[serde(default)]
    pub input_hud: InputHudConfig,

    /// Context menu preferences
    #[serde(default)]
    pub context_menu: ContextMenuUiConfig,

    /// Toolbar visibility and pinning options
    #[serde(default)]
    pub toolbar: ToolbarConfig,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            theme: UiTheme::default(),
            reduced_motion: ReducedMotion::default(),
            language: Language::default(),
            show_status_bar: default_show_status(),
            status_bar_interactive: default_status_bar_interactive(),
            show_status_selection_info: default_status_bar_item_visible(),
            show_status_board_badge: default_show_status_board_badge(),
            show_status_page_badge: default_show_status_page_badge(),
            show_status_color: default_status_bar_item_visible(),
            show_status_tool: default_status_bar_item_visible(),
            show_status_size: default_status_bar_item_visible(),
            show_status_context_indicators: default_status_bar_item_visible(),
            show_toolbar_hint: default_show_toolbar_hint(),
            show_status_help: default_status_bar_item_visible(),
            show_status_about: default_show_status_about(),
            show_floating_badge: default_show_floating_badge(),
            show_floating_badge_always: default_show_page_badge_with_status_bar(),
            show_frozen_badge: default_show_frozen_badge(),
            status_bar_position: default_status_position(),
            status_bar_style: StatusBarStyle::default(),
            help_overlay_style: HelpOverlayStyle::default(),
            help_overlay_context_filter: default_help_overlay_context_filter(),
            show_capabilities_warning: default_show_capabilities_warning(),
            show_onboarding_hints: default_show_onboarding_hints(),
            show_shape_size_readout: default_show_shape_size_readout(),
            scroll_passthrough: false,
            preferred_output: None,
            multi_monitor_enabled: default_multi_monitor_enabled(),
            keep_light_overlays_on_all_outputs: false,
            show_light_mode_toasts: default_show_light_mode_toasts(),
            active_output_badge: default_active_output_badge(),
            active_output_badge_always: false,
            command_palette_toast_duration_ms: default_command_palette_toast_duration_ms(),
            xdg_fullscreen: default_xdg_fullscreen(),
            xdg_focus_loss_behavior: default_xdg_focus_loss_behavior(),
            radial_menu_mouse_binding: default_radial_menu_mouse_binding(),
            click_highlight: ClickHighlightConfig::default(),
            input_hud: InputHudConfig::default(),
            context_menu: ContextMenuUiConfig::default(),
            toolbar: ToolbarConfig::default(),
        }
    }
}

impl UiConfig {
    #[must_use]
    pub fn status_bar_item_visible(&self, item: StatusBarItem) -> bool {
        match item {
            StatusBarItem::ActiveOutput => self.active_output_badge,
            StatusBarItem::SelectionInfo => self.show_status_selection_info,
            StatusBarItem::Board => self.show_status_board_badge,
            StatusBarItem::Page => self.show_status_page_badge,
            StatusBarItem::Color => self.show_status_color,
            StatusBarItem::Tool => self.show_status_tool,
            StatusBarItem::Size => self.show_status_size,
            StatusBarItem::ContextIndicators => self.show_status_context_indicators,
            StatusBarItem::ToolbarHint => self.show_toolbar_hint,
            StatusBarItem::Help => self.show_status_help,
            StatusBarItem::About => self.show_status_about,
        }
    }

    pub fn set_status_bar_item_visible(&mut self, item: StatusBarItem, visible: bool) {
        match item {
            StatusBarItem::ActiveOutput => self.active_output_badge = visible,
            StatusBarItem::SelectionInfo => self.show_status_selection_info = visible,
            StatusBarItem::Board => self.show_status_board_badge = visible,
            StatusBarItem::Page => self.show_status_page_badge = visible,
            StatusBarItem::Color => self.show_status_color = visible,
            StatusBarItem::Tool => self.show_status_tool = visible,
            StatusBarItem::Size => self.show_status_size = visible,
            StatusBarItem::ContextIndicators => self.show_status_context_indicators = visible,
            StatusBarItem::ToolbarHint => self.show_toolbar_hint = visible,
            StatusBarItem::Help => self.show_status_help = visible,
            StatusBarItem::About => self.show_status_about = visible,
        }
    }
}

fn default_show_status() -> bool {
    true
}

fn default_status_bar_interactive() -> bool {
    true
}

fn default_status_bar_item_visible() -> bool {
    true
}

fn default_show_status_board_badge() -> bool {
    true
}

fn default_show_status_page_badge() -> bool {
    true
}

fn default_show_toolbar_hint() -> bool {
    true
}

fn default_show_floating_badge() -> bool {
    true
}

fn default_show_page_badge_with_status_bar() -> bool {
    false
}

fn default_show_frozen_badge() -> bool {
    false
}

fn default_xdg_fullscreen() -> bool {
    false
}

fn default_xdg_focus_loss_behavior() -> XdgFocusLossBehavior {
    if use_gnome_fallback_defaults() {
        XdgFocusLossBehavior::Stay
    } else {
        XdgFocusLossBehavior::Exit
    }
}

fn use_gnome_fallback_defaults() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    DESKTOP_ENV_KEYS
        .iter()
        .filter_map(|key| env::var(key).ok())
        .any(|value| {
            let value = value.to_lowercase();
            value.contains("ubuntu") || value.contains("gnome")
        })
}

fn default_help_overlay_context_filter() -> bool {
    true
}

fn default_show_capabilities_warning() -> bool {
    true
}

fn default_show_onboarding_hints() -> bool {
    true
}

fn default_show_shape_size_readout() -> bool {
    true
}

fn default_command_palette_toast_duration_ms() -> u64 {
    1500
}

fn default_multi_monitor_enabled() -> bool {
    true
}

fn default_show_light_mode_toasts() -> bool {
    true
}

fn default_active_output_badge() -> bool {
    true
}

fn default_show_status_about() -> bool {
    false
}

fn default_status_position() -> StatusPosition {
    StatusPosition::BottomLeft
}

fn default_radial_menu_mouse_binding() -> RadialMenuMouseBinding {
    RadialMenuMouseBinding::Middle
}
