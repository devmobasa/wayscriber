use crate::config::enums::ColorSpec;
use crate::domain::{Action, Color, DragBindableTool, DragTool, EraserMode};
use crate::draw::shape::{BlurStyle, REGULAR_POLYGON_DEFAULT_SIDES};
use serde::{Deserialize, Serialize};

/// Maximum quick colors rendered by dense palette UIs.
pub const QUICK_COLOR_RENDER_LIMIT: usize = 24;

/// Default tolerance used when selecting or targeting drawn shapes.
pub(crate) const DEFAULT_HIT_TEST_TOLERANCE: f64 = 6.0;

/// Default release-time smoothing level for freehand and marker strokes.
pub const DEFAULT_PEN_SMOOTHING: u8 = 3;

/// Shape Pen recognition levels, from precise to forgiving. The default leans
/// forgiving: quick shapes should become shapes, and one undo returns the ink.
pub const DEFAULT_SHAPE_RECOGNITION_SENSITIVITY: u8 = 3;
pub const MAX_SHAPE_RECOGNITION_SENSITIVITY: u8 = 4;

/// Drawing-related settings.
///
/// Controls the default appearance of drawing tools when the overlay first opens.
/// Some values can also be changed at runtime using keybindings.
#[cfg_attr(feature = "config-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawingConfig {
    /// Default pen color - a named color (red, green, blue, yellow, orange, pink, white,
    /// black), a `#RRGGBB` or `#RRGGBBAA` hex string, or an RGB(A) array like
    /// `[255, 0, 0]` / `[255, 0, 0, 128]`. See [`ColorSpec`] for the accepted forms.
    #[serde(default = "default_color")]
    pub default_color: ColorSpec,

    /// Share the active drawing color across tools instead of remembering a separate color per tool.
    ///
    /// When enabled, switching tools or holding a drag-tool modifier keeps the current color while
    /// each tool continues to remember its own thickness.
    #[serde(default)]
    pub share_tool_color: bool,

    /// Configurable colors selected by the quick color actions.
    #[serde(
        default,
        skip_serializing_if = "QuickColorsConfig::is_implicit_default"
    )]
    pub quick_colors: QuickColorsConfig,

    /// Default pen thickness in pixels (valid range: 1.0 - 50.0)
    #[serde(default = "default_thickness")]
    pub default_thickness: f64,

    /// Default eraser size in pixels (valid range: 1.0 - 50.0)
    #[serde(default = "default_eraser_size")]
    pub default_eraser_size: f64,

    /// Default eraser behavior (brush or stroke)
    #[serde(default = "default_eraser_mode")]
    pub default_eraser_mode: EraserMode,

    /// How the blur tool obscures its region by default
    #[serde(default = "default_blur_style")]
    pub default_blur_style: BlurStyle,

    /// Default marker opacity multiplier (0.05 - 0.9), applied to the current color alpha
    #[serde(default = "default_marker_opacity")]
    pub marker_opacity: f64,

    /// Font families the **Cycle Font Family** action steps through.
    ///
    /// Any installed family name is valid. An empty list turns the action off.
    /// This does not restrict the font a text shape can carry; it is the short
    /// list worth reaching for from the keyboard mid-demo.
    #[serde(default = "default_font_cycle")]
    pub font_cycle: Vec<String>,

    /// Release-time smoothing passes for freehand and marker strokes (0 - 6).
    ///
    /// 0 keeps the exact path the pointer drew. Higher values clean up the
    /// finished stroke without moving either of its endpoints. The live stroke
    /// always follows the raw pointer, whatever this is set to.
    #[serde(default = "default_pen_smoothing")]
    pub pen_smoothing: u8,

    /// How readily Shape Pen turns ink into lines, ellipses, rectangles, or triangles (0 - 4).
    #[serde(default = "default_shape_recognition_sensitivity")]
    pub shape_recognition_sensitivity: u8,

    /// Whether Shape Pen results snap to nearby board-paper lines and points.
    #[serde(default = "default_shape_recognition_grid_snap")]
    pub shape_recognition_grid_snap: bool,

    /// Whether Shape Pen briefly names the shape it recognized, with the undo
    /// shortcut that turns it back into ink.
    #[serde(default = "default_shape_recognition_feedback")]
    pub shape_recognition_feedback: bool,

    /// Whether shapes start filled when applicable
    #[serde(default = "default_fill_enabled")]
    pub default_fill_enabled: bool,

    /// Default side count for the regular polygon tool (valid range: 3 - 12)
    #[serde(default = "default_polygon_sides")]
    pub polygon_sides: u8,

    /// Default font size for text mode in points (valid range: 8.0 - 72.0)
    #[serde(default = "default_font_size")]
    pub default_font_size: f64,

    /// Hit-test tolerance in pixels for selection (valid range: 1.0 - 20.0)
    #[serde(default = "default_hit_test_tolerance")]
    pub hit_test_tolerance: f64,

    /// Number of shapes processed linearly before enabling spatial index
    #[serde(default = "default_hit_test_threshold")]
    pub hit_test_linear_threshold: usize,

    /// Maximum undo actions retained (valid range: 10 - 1000)
    #[serde(default = "default_undo_stack_limit")]
    pub undo_stack_limit: usize,

    /// Tool used for drag with no modifier.
    #[serde(default = "default_drag_tool")]
    pub drag_tool: DragBindableTool,

    /// Tool used for Shift+drag.
    #[serde(default = "default_shift_drag_tool")]
    pub shift_drag_tool: DragBindableTool,

    /// Tool used for Ctrl+drag.
    #[serde(default = "default_ctrl_drag_tool")]
    pub ctrl_drag_tool: DragBindableTool,

    /// Tool used for Ctrl+Shift+drag.
    #[serde(default = "default_ctrl_shift_drag_tool")]
    pub ctrl_shift_drag_tool: DragBindableTool,

    /// Tool used for Tab+drag.
    #[serde(default = "default_tab_drag_tool")]
    pub tab_drag_tool: DragBindableTool,

    /// Optional per-mouse-button drag tool mapping.
    ///
    /// When omitted, the legacy drag-tool fields above apply to left-button
    /// drags and right/middle buttons keep their built-in behavior.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drag_tools: Option<MouseDragToolsConfig>,

    /// Font family name for text rendering (e.g., "Sans", "Monospace", "JetBrains Mono")
    /// Falls back to "Sans" if the specified font is not available
    /// Note: Install fonts system-wide and reference by family name
    #[serde(default = "default_font_family")]
    pub font_family: String,

    /// Font weight (e.g., "normal", "bold", "light", 400, 700)
    /// Can be a named weight or a numeric value (100-900)
    #[serde(default = "default_font_weight")]
    pub font_weight: String,

    /// Font style (e.g., "normal", "italic", "oblique")
    #[serde(default = "default_font_style")]
    pub font_style: String,

    /// Enable semi-transparent background box behind text for better contrast
    #[serde(default = "default_text_background")]
    pub text_background_enabled: bool,

    /// Draw a contrasting outline around text for readability.
    #[serde(default = "default_text_halo")]
    pub text_halo_enabled: bool,
}

impl Default for DrawingConfig {
    fn default() -> Self {
        Self {
            default_color: default_color(),
            share_tool_color: false,
            quick_colors: QuickColorsConfig::default(),
            default_thickness: default_thickness(),
            default_eraser_size: default_eraser_size(),
            default_eraser_mode: default_eraser_mode(),
            default_blur_style: default_blur_style(),
            marker_opacity: default_marker_opacity(),
            font_cycle: default_font_cycle(),
            pen_smoothing: default_pen_smoothing(),
            shape_recognition_sensitivity: default_shape_recognition_sensitivity(),
            shape_recognition_grid_snap: default_shape_recognition_grid_snap(),
            shape_recognition_feedback: default_shape_recognition_feedback(),
            default_fill_enabled: default_fill_enabled(),
            polygon_sides: default_polygon_sides(),
            default_font_size: default_font_size(),
            hit_test_tolerance: default_hit_test_tolerance(),
            hit_test_linear_threshold: default_hit_test_threshold(),
            undo_stack_limit: default_undo_stack_limit(),
            drag_tool: default_drag_tool(),
            shift_drag_tool: default_shift_drag_tool(),
            ctrl_drag_tool: default_ctrl_drag_tool(),
            ctrl_shift_drag_tool: default_ctrl_shift_drag_tool(),
            tab_drag_tool: default_tab_drag_tool(),
            drag_tools: None,
            font_family: default_font_family(),
            font_weight: default_font_weight(),
            font_style: default_font_style(),
            text_background_enabled: default_text_background(),
            text_halo_enabled: default_text_halo(),
        }
    }
}

/// Ordered quick color palette.
///
/// The first eight entries are selected by the existing quick color actions.
/// Additional entries are shown in palette UIs where space allows.
#[cfg_attr(feature = "config-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct QuickColorsConfig {
    pub entries: Vec<QuickColorConfig>,
    #[serde(skip)]
    #[cfg_attr(feature = "config-schema", schemars(skip))]
    configured_entry_count: Option<usize>,
}

impl Default for QuickColorsConfig {
    fn default() -> Self {
        Self {
            entries: default_quick_color_entries(),
            configured_entry_count: None,
        }
    }
}

impl<'de> Deserialize<'de> for QuickColorsConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let entries = Vec::<QuickColorConfig>::deserialize(deserializer)?;
        let configured_entry_count = Some(entries.len());
        Ok(Self {
            entries,
            configured_entry_count,
        })
    }
}

impl QuickColorsConfig {
    #[must_use]
    pub fn effective_entries(&self) -> Vec<QuickColorConfig> {
        if self.entries.is_empty() {
            return default_quick_color_entries();
        }

        let mut entries = self.entries.clone();
        let defaults = default_shortcut_quick_color_entries();
        if entries.len() < QuickColorSlot::ALL.len() {
            entries.extend(defaults.into_iter().skip(entries.len()));
        }
        entries
    }

    #[must_use]
    pub fn configured_entry_count(&self) -> Option<usize> {
        self.configured_entry_count
    }

    #[allow(dead_code)]
    pub fn set_entries(&mut self, entries: Vec<QuickColorConfig>) {
        self.configured_entry_count = Some(entries.len());
        self.entries = entries;
    }

    /// Recolor one slot in place, keeping its authored label: the runtime
    /// counterpart of [`QuickColorPalette::set_color_for_index`], used when a
    /// swatch is recolored from the toolbar. The stored list is materialized
    /// from [`Self::effective_entries`] first, so recoloring a slot that was
    /// only implied by the defaults writes a complete palette rather than a
    /// hole.
    ///
    /// The outcome is reported rather than returned as a plain "changed" flag
    /// because a caller writing to disk has to tell an idempotent write apart
    /// from a slot that is not in the palette at all.
    #[allow(dead_code)]
    pub fn set_color_at(&mut self, index: usize, color: Color) -> QuickColorWrite {
        let spec = ColorSpec::from(color);
        let mut entries = self.effective_entries();
        match entries.get_mut(index) {
            Some(entry) if entry.color == spec => QuickColorWrite::Unchanged,
            Some(entry) => {
                entry.color = spec;
                self.set_entries(entries);
                QuickColorWrite::Written
            }
            None => QuickColorWrite::SlotMissing,
        }
    }

    #[allow(dead_code)]
    pub fn replace_entries_preserving_source(&mut self, entries: Vec<QuickColorConfig>) {
        self.entries = entries;
    }

    #[must_use]
    pub fn is_implicit_default(&self) -> bool {
        self.configured_entry_count.is_none() && self.entries == default_quick_color_entries()
    }
}

/// What a [`QuickColorsConfig::set_color_at`] call did to the palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickColorWrite {
    /// The slot now holds the requested color.
    Written,
    /// The slot already held it, so the document is untouched.
    Unchanged,
    /// The palette has no such slot; nothing could be written.
    SlotMissing,
}

#[cfg_attr(feature = "config-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickColorConfig {
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_color")]
    pub color: ColorSpec,
}

impl QuickColorConfig {
    #[must_use]
    pub fn resolved_label(&self, index: usize) -> String {
        quick_color_label(self, index)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuickColorSlot {
    Red,
    Green,
    Blue,
    Yellow,
    Orange,
    Pink,
    White,
    Black,
}

impl QuickColorSlot {
    pub const ALL: [Self; 8] = [
        Self::Red,
        Self::Green,
        Self::Blue,
        Self::Yellow,
        Self::Orange,
        Self::Pink,
        Self::White,
        Self::Black,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Yellow => "Yellow",
            Self::Orange => "Orange",
            Self::Pink => "Pink",
            Self::White => "White",
            Self::Black => "Black",
        }
    }

    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    #[must_use]
    pub fn action(self) -> Action {
        match self {
            Self::Red => Action::SetColorRed,
            Self::Green => Action::SetColorGreen,
            Self::Blue => Action::SetColorBlue,
            Self::Yellow => Action::SetColorYellow,
            Self::Orange => Action::SetColorOrange,
            Self::Pink => Action::SetColorPink,
            Self::White => Action::SetColorWhite,
            Self::Black => Action::SetColorBlack,
        }
    }

    #[must_use]
    pub fn fallback_key(self) -> &'static str {
        match self {
            Self::Red => "R",
            Self::Green => "G",
            Self::Blue => "B",
            Self::Yellow => "Y",
            Self::Orange => "O",
            Self::Pink => "P",
            Self::White => "W",
            Self::Black => "K",
        }
    }

    #[must_use]
    pub fn from_action(action: Action) -> Option<Self> {
        match action {
            Action::SetColorRed => Some(Self::Red),
            Action::SetColorGreen => Some(Self::Green),
            Action::SetColorBlue => Some(Self::Blue),
            Action::SetColorYellow => Some(Self::Yellow),
            Action::SetColorOrange => Some(Self::Orange),
            Action::SetColorPink => Some(Self::Pink),
            Action::SetColorWhite => Some(Self::White),
            Action::SetColorBlack => Some(Self::Black),
            _ => None,
        }
    }

    #[must_use]
    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuickColorPaletteEntry {
    pub label: String,
    pub color: Color,
}

/// Runtime palette resolved from quick color config.
#[derive(Debug, Clone, PartialEq)]
pub struct QuickColorPalette {
    entries: Vec<QuickColorPaletteEntry>,
    radial_render_len: usize,
}

impl QuickColorPalette {
    #[must_use]
    pub fn from_config(config: &QuickColorsConfig) -> Self {
        if config.entries.is_empty() {
            return Self::default();
        }
        let entries = config
            .effective_entries()
            .into_iter()
            .enumerate()
            .map(|(index, entry)| QuickColorPaletteEntry {
                label: entry.resolved_label(index),
                color: entry.color.to_color(),
            })
            .collect::<Vec<_>>();
        let radial_render_len =
            radial_render_len_for(entries.len(), config.configured_entry_count());
        Self {
            entries,
            radial_render_len,
        }
    }

    #[cfg(test)]
    #[must_use]
    pub fn from_entries(entries: Vec<QuickColorPaletteEntry>) -> Self {
        let radial_render_len = entries.len().min(QUICK_COLOR_RENDER_LIMIT);
        Self {
            entries,
            radial_render_len,
        }
    }

    #[must_use]
    pub fn rendered_entries(&self) -> &[QuickColorPaletteEntry] {
        let len = self.rendered_len();
        &self.entries[..len]
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn rendered_len(&self) -> usize {
        if self.is_empty() {
            return 0;
        }
        self.entries.len().min(QUICK_COLOR_RENDER_LIMIT)
    }

    #[must_use]
    pub fn radial_rendered_entries(&self) -> &[QuickColorPaletteEntry] {
        let len = self.radial_rendered_len();
        &self.entries[..len]
    }

    #[must_use]
    pub fn radial_rendered_len(&self) -> usize {
        self.radial_render_len.min(self.rendered_len())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub fn entry(&self, index: usize) -> Option<&QuickColorPaletteEntry> {
        self.entries.get(index)
    }

    /// Recolor one slot in place, keeping its label and shortcut identity: a
    /// slot is "the red key", so changing what color it paints does not rename
    /// it. Returns false when the index is past the palette, which is how a
    /// stale click on a shrunken palette resolves to no change.
    pub fn set_color_for_index(&mut self, index: usize, color: Color) -> bool {
        match self.entries.get_mut(index) {
            Some(entry) if entry.color != color => {
                entry.color = color;
                true
            }
            _ => false,
        }
    }

    #[must_use]
    pub fn color_for_action(&self, action: Action) -> Option<Color> {
        let index = QuickColorSlot::from_action(action)?.index();
        self.color_for_index(index)
    }

    #[must_use]
    pub fn color_for_index(&self, index: usize) -> Option<Color> {
        self.entry(index).map(|entry| entry.color)
    }

    #[cfg(test)]
    #[must_use]
    pub fn rendered_color_for_index(&self, index: usize) -> Option<Color> {
        self.rendered_entries().get(index).map(|entry| entry.color)
    }

    #[must_use]
    pub fn radial_color_for_index(&self, index: usize) -> Option<Color> {
        self.radial_rendered_entries()
            .get(index)
            .map(|entry| entry.color)
    }

    pub fn action_for_index(index: usize) -> Option<Action> {
        QuickColorSlot::from_index(index).map(QuickColorSlot::action)
    }

    #[must_use]
    pub fn cache_key(&self) -> String {
        let entries = self
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                format!("{}={}={}", index, entry.label, color_cache_key(entry.color))
            })
            .collect::<Vec<_>>()
            .join("|");
        format!("radial={};{entries}", self.radial_rendered_len())
    }
}

impl Default for QuickColorPalette {
    fn default() -> Self {
        let entries = default_quick_color_entries()
            .into_iter()
            .map(|entry| QuickColorPaletteEntry {
                label: entry.label,
                color: entry.color.to_color(),
            })
            .collect::<Vec<_>>();
        let radial_render_len = radial_render_len_for(entries.len(), None);
        Self {
            entries,
            radial_render_len,
        }
    }
}

/// Drag bindings for all supported mouse buttons.
#[cfg_attr(feature = "config-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MouseDragToolsConfig {
    /// Left mouse button drag bindings.
    #[serde(default = "default_left_drag_button")]
    pub left: DragButtonConfig,

    /// Right mouse button drag bindings.
    #[serde(default = "default_button_behavior_drag_button")]
    pub right: DragButtonConfig,

    /// Middle mouse button drag bindings.
    #[serde(default = "default_button_behavior_drag_button")]
    pub middle: DragButtonConfig,

    /// Whether the left table was present in the user's config.
    #[serde(skip)]
    #[cfg_attr(feature = "config-schema", schemars(skip))]
    left_explicit: bool,
}

impl MouseDragToolsConfig {
    #[must_use]
    pub fn from_legacy(
        drag_tool: DragBindableTool,
        shift_drag_tool: DragBindableTool,
        ctrl_drag_tool: DragBindableTool,
        ctrl_shift_drag_tool: DragBindableTool,
        tab_drag_tool: DragBindableTool,
    ) -> Self {
        Self {
            left: DragButtonConfig::from_legacy(
                drag_tool,
                shift_drag_tool,
                ctrl_drag_tool,
                ctrl_shift_drag_tool,
                tab_drag_tool,
            ),
            right: DragButtonConfig::button_behavior(),
            middle: DragButtonConfig::button_behavior(),
            left_explicit: false,
        }
    }

    #[must_use]
    pub fn from_buttons(
        left: DragButtonConfig,
        right: DragButtonConfig,
        middle: DragButtonConfig,
    ) -> Self {
        Self {
            left,
            right,
            middle,
            left_explicit: true,
        }
    }

    #[must_use]
    pub fn left_explicit(&self) -> bool {
        self.left_explicit
    }

    #[must_use]
    pub fn resolve_with_left_defaults(mut self, left_defaults: &DragButtonConfig) -> Self {
        if self.left_explicit() {
            self.left.apply_defaults_from(left_defaults);
        } else {
            self.left = left_defaults.clone();
        }
        self.left_explicit = true;
        self
    }
}

impl<'de> Deserialize<'de> for MouseDragToolsConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct MouseDragToolsConfigFields {
            left: Option<DragButtonConfig>,
            right: Option<DragButtonConfig>,
            middle: Option<DragButtonConfig>,
        }

        let fields = MouseDragToolsConfigFields::deserialize(deserializer)?;
        let left_explicit = fields.left.is_some();
        Ok(Self {
            left: fields.left.unwrap_or_else(default_left_drag_button),
            right: fields
                .right
                .unwrap_or_else(default_button_behavior_drag_button),
            middle: fields
                .middle
                .unwrap_or_else(default_button_behavior_drag_button),
            left_explicit,
        })
    }
}

impl Default for MouseDragToolsConfig {
    fn default() -> Self {
        Self::from_legacy(
            default_drag_tool(),
            default_shift_drag_tool(),
            default_ctrl_drag_tool(),
            default_ctrl_shift_drag_tool(),
            default_tab_drag_tool(),
        )
    }
}

/// Drag bindings for one mouse button.
#[cfg_attr(feature = "config-schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DragButtonConfig {
    /// Tool/action used for drag with no modifier.
    #[serde(default = "default_button_behavior_drag_tool")]
    pub drag_tool: DragTool,
    /// Optional color used for drag with no modifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drag_color: Option<ColorSpec>,

    /// Tool/action used for Shift+drag.
    #[serde(default = "default_button_behavior_drag_tool")]
    pub shift_drag_tool: DragTool,
    /// Optional color used for Shift+drag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift_drag_color: Option<ColorSpec>,

    /// Tool/action used for Ctrl+drag.
    #[serde(default = "default_button_behavior_drag_tool")]
    pub ctrl_drag_tool: DragTool,
    /// Optional color used for Ctrl+drag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ctrl_drag_color: Option<ColorSpec>,

    /// Tool/action used for Ctrl+Shift+drag.
    #[serde(default = "default_button_behavior_drag_tool")]
    pub ctrl_shift_drag_tool: DragTool,
    /// Optional color used for Ctrl+Shift+drag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ctrl_shift_drag_color: Option<ColorSpec>,

    /// Tool/action used for Tab+drag.
    #[serde(default = "default_button_behavior_drag_tool")]
    pub tab_drag_tool: DragTool,
    /// Optional color used for Tab+drag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_drag_color: Option<ColorSpec>,
}

impl DragButtonConfig {
    #[must_use]
    pub fn from_legacy(
        drag_tool: DragBindableTool,
        shift_drag_tool: DragBindableTool,
        ctrl_drag_tool: DragBindableTool,
        ctrl_shift_drag_tool: DragBindableTool,
        tab_drag_tool: DragBindableTool,
    ) -> Self {
        Self {
            drag_tool: drag_tool.to_drag_tool(),
            drag_color: None,
            shift_drag_tool: shift_drag_tool.to_drag_tool(),
            shift_drag_color: None,
            ctrl_drag_tool: ctrl_drag_tool.to_drag_tool(),
            ctrl_drag_color: None,
            ctrl_shift_drag_tool: ctrl_shift_drag_tool.to_drag_tool(),
            ctrl_shift_drag_color: None,
            tab_drag_tool: tab_drag_tool.to_drag_tool(),
            tab_drag_color: None,
        }
    }

    #[must_use]
    pub fn button_behavior() -> Self {
        Self {
            drag_tool: DragTool::Default,
            drag_color: None,
            shift_drag_tool: DragTool::Default,
            shift_drag_color: None,
            ctrl_drag_tool: DragTool::Default,
            ctrl_drag_color: None,
            ctrl_shift_drag_tool: DragTool::Default,
            ctrl_shift_drag_color: None,
            tab_drag_tool: DragTool::Default,
            tab_drag_color: None,
        }
    }

    fn apply_defaults_from(&mut self, defaults: &Self) {
        if self.drag_tool == DragTool::Default {
            self.drag_tool = defaults.drag_tool;
            if self.drag_color.is_none() {
                self.drag_color = defaults.drag_color.clone();
            }
        }
        if self.shift_drag_tool == DragTool::Default {
            self.shift_drag_tool = defaults.shift_drag_tool;
            if self.shift_drag_color.is_none() {
                self.shift_drag_color = defaults.shift_drag_color.clone();
            }
        }
        if self.ctrl_drag_tool == DragTool::Default {
            self.ctrl_drag_tool = defaults.ctrl_drag_tool;
            if self.ctrl_drag_color.is_none() {
                self.ctrl_drag_color = defaults.ctrl_drag_color.clone();
            }
        }
        if self.ctrl_shift_drag_tool == DragTool::Default {
            self.ctrl_shift_drag_tool = defaults.ctrl_shift_drag_tool;
            if self.ctrl_shift_drag_color.is_none() {
                self.ctrl_shift_drag_color = defaults.ctrl_shift_drag_color.clone();
            }
        }
        if self.tab_drag_tool == DragTool::Default {
            self.tab_drag_tool = defaults.tab_drag_tool;
            if self.tab_drag_color.is_none() {
                self.tab_drag_color = defaults.tab_drag_color.clone();
            }
        }
    }
}

impl Default for DragButtonConfig {
    fn default() -> Self {
        Self::button_behavior()
    }
}

impl DrawingConfig {
    #[must_use]
    pub fn effective_drag_tools(&self) -> MouseDragToolsConfig {
        match self.drag_tools.clone() {
            Some(drag_tools) => {
                let legacy_left = DragButtonConfig::from_legacy(
                    self.drag_tool,
                    self.shift_drag_tool,
                    self.ctrl_drag_tool,
                    self.ctrl_shift_drag_tool,
                    self.tab_drag_tool,
                );
                drag_tools.resolve_with_left_defaults(&legacy_left)
            }
            None => MouseDragToolsConfig::from_buttons(
                DragButtonConfig::from_legacy(
                    self.drag_tool,
                    self.shift_drag_tool,
                    self.ctrl_drag_tool,
                    self.ctrl_shift_drag_tool,
                    self.tab_drag_tool,
                ),
                DragButtonConfig::button_behavior(),
                DragButtonConfig::button_behavior(),
            ),
        }
    }
}

fn default_color() -> ColorSpec {
    ColorSpec::Name("red".to_string())
}

/// Tuned default palette for the R/G/B/Y/O/P/W/K shortcut slots. Named colors
/// are used deliberately so the slots resolve through the shared tuned palette
/// constants in `domain::color` and bit-match `default_color = "red"` as well
/// as the board auto-adjust pen colors (swatch selection relies on exact color
/// equality).
fn default_shortcut_quick_color_entries() -> Vec<QuickColorConfig> {
    [
        ("Red", "red"),
        ("Green", "green"),
        ("Blue", "blue"),
        ("Yellow", "yellow"),
        ("Orange", "orange"),
        ("Pink", "pink"),
        ("White", "white"),
        ("Black", "black"),
    ]
    .into_iter()
    .map(|(label, color)| QuickColorConfig {
        label: label.to_string(),
        color: ColorSpec::Name(color.to_string()),
    })
    .collect()
}

/// The color the built-in palette ships for a quick-color slot. Slots past the
/// built-in palette were added by the user, so they have no default to restore.
#[must_use]
pub fn default_quick_color_for_index(index: usize) -> Option<Color> {
    default_quick_color_entries()
        .get(index)
        .map(|entry| entry.color.to_color())
}

fn default_quick_color_entries() -> Vec<QuickColorConfig> {
    let mut entries = default_shortcut_quick_color_entries();
    entries.extend([
        QuickColorConfig {
            label: "Cyan".to_string(),
            color: ColorSpec::Rgb([0, 255, 255]),
        },
        QuickColorConfig {
            label: "Purple".to_string(),
            color: ColorSpec::Rgb([153, 102, 204]),
        },
        QuickColorConfig {
            label: "Gray".to_string(),
            color: ColorSpec::Rgb([102, 102, 102]),
        },
    ]);
    entries
}

fn radial_render_len_for(entry_len: usize, configured_entry_count: Option<usize>) -> usize {
    let shortcut_len = QuickColorSlot::ALL.len();
    let len = match configured_entry_count {
        Some(count) if count > shortcut_len => entry_len,
        _ => entry_len.min(shortcut_len),
    };
    len.min(QUICK_COLOR_RENDER_LIMIT)
}

fn quick_color_label(entry: &QuickColorConfig, index: usize) -> String {
    let trimmed = entry.label.trim();
    if trimmed.is_empty() {
        QuickColorSlot::from_index(index)
            .map_or("Quick color", QuickColorSlot::label)
            .to_string()
    } else {
        trimmed.to_string()
    }
}

/// Fingerprint of one palette color for [`QuickColorPalette::cache_key`].
///
/// Alpha is always included: the radial menu caches its static surface by this
/// key, so an alpha-only recolor of an inactive slot must still invalidate it.
/// This never reaches a config file, so widening it costs no compatibility.
fn color_cache_key(color: Color) -> String {
    let clamp = |v: f64| -> u8 { (v.clamp(0.0, 1.0) * 255.0).round().min(255.0) as u8 };
    format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        clamp(color.r),
        clamp(color.g),
        clamp(color.b),
        clamp(color.a)
    )
}

fn default_thickness() -> f64 {
    3.0
}

fn default_eraser_size() -> f64 {
    12.0
}

fn default_eraser_mode() -> EraserMode {
    EraserMode::Brush
}

fn default_blur_style() -> BlurStyle {
    BlurStyle::Gaussian
}

fn default_marker_opacity() -> f64 {
    0.32
}

/// The three families every desktop has, in the order most people want them:
/// prose, code, then something with serifs for contrast on a slide.
fn default_font_cycle() -> Vec<String> {
    vec![
        "Sans".to_string(),
        "Monospace".to_string(),
        "Serif".to_string(),
    ]
}

/// A middle setting. Enough to take the shake out of a normal hand, little
/// enough that a deliberate corner is still a corner.
fn default_pen_smoothing() -> u8 {
    DEFAULT_PEN_SMOOTHING
}

fn default_shape_recognition_sensitivity() -> u8 {
    DEFAULT_SHAPE_RECOGNITION_SENSITIVITY
}

fn default_shape_recognition_grid_snap() -> bool {
    true
}

fn default_shape_recognition_feedback() -> bool {
    true
}

fn default_fill_enabled() -> bool {
    false
}

fn default_polygon_sides() -> u8 {
    REGULAR_POLYGON_DEFAULT_SIDES
}

fn default_font_size() -> f64 {
    32.0
}

fn default_font_family() -> String {
    "Sans".to_string()
}

fn default_font_weight() -> String {
    "bold".to_string()
}

fn default_font_style() -> String {
    "normal".to_string()
}

fn default_text_background() -> bool {
    false
}

fn default_text_halo() -> bool {
    true
}

fn default_hit_test_tolerance() -> f64 {
    DEFAULT_HIT_TEST_TOLERANCE
}

fn default_hit_test_threshold() -> usize {
    400
}

fn default_undo_stack_limit() -> usize {
    100
}

fn default_drag_tool() -> DragBindableTool {
    DragBindableTool::Pen
}

fn default_shift_drag_tool() -> DragBindableTool {
    DragBindableTool::Line
}

fn default_ctrl_drag_tool() -> DragBindableTool {
    DragBindableTool::Rect
}

fn default_ctrl_shift_drag_tool() -> DragBindableTool {
    DragBindableTool::Arrow
}

fn default_tab_drag_tool() -> DragBindableTool {
    DragBindableTool::Ellipse
}

fn default_button_behavior_drag_tool() -> DragTool {
    DragTool::Default
}

fn default_left_drag_button() -> DragButtonConfig {
    DragButtonConfig::from_legacy(
        default_drag_tool(),
        default_shift_drag_tool(),
        default_ctrl_drag_tool(),
        default_ctrl_shift_drag_tool(),
        default_tab_drag_tool(),
    )
}

fn default_button_behavior_drag_button() -> DragButtonConfig {
    DragButtonConfig::button_behavior()
}
