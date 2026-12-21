use super::super::*;

#[test]
fn json_schema_includes_expected_sections() {
    let schema = Config::json_schema();
    let properties = schema
        .get("properties")
        .and_then(|value| value.as_object())
        .expect("schema should contain properties object");

    for key in [
        "drawing",
        "history",
        "arrow",
        "performance",
        "ui",
        "render_profiles",
        "boards",
        "board",
        "keybindings",
        "capture",
        "export",
        "session",
    ] {
        assert!(properties.contains_key(key), "missing schema field {key}");
    }
}

#[test]
fn performance_metadata_paths_exist_in_json_schema() {
    let schema = Config::json_schema();
    for metadata in PERFORMANCE_FIELD_METADATA {
        assert!(
            schema_contains_path(&schema, metadata.path),
            "schema missing metadata path {}",
            metadata.path
        );
    }
}

#[test]
fn laser_paths_exist_in_json_schema() {
    let schema = Config::json_schema();
    for path in [
        "laser.color",
        "laser.width",
        "laser.hold_ms",
        "laser.fade_ms",
    ] {
        assert!(
            schema_contains_path(&schema, path),
            "schema missing laser path {path}"
        );
    }
}

#[test]
fn region_capture_paths_exist_in_json_schema() {
    let schema = Config::json_schema();
    for path in [
        "capture.region.picker",
        "capture.region.show_size_readout",
        "capture.region.show_loupe",
        "capture.region.show_legend",
    ] {
        assert!(
            schema_contains_path(&schema, path),
            "schema missing region capture path {path}"
        );
    }
}

#[test]
fn capture_include_drawings_exists_in_json_schema() {
    let schema = Config::json_schema();
    assert!(
        schema_contains_path(&schema, "capture.include_drawings"),
        "schema missing capture drawing preference"
    );
}

#[test]
fn scroll_passthrough_exists_in_json_schema() {
    let schema = Config::json_schema();
    assert!(
        schema_contains_path(&schema, "ui.scroll_passthrough"),
        "schema missing scroll passthrough preference"
    );
}

#[test]
fn shape_size_readout_exists_in_json_schema() {
    let schema = Config::json_schema();
    assert!(
        schema_contains_path(&schema, "ui.show_shape_size_readout"),
        "schema missing shape size readout preference"
    );
}

#[test]
fn light_mode_toasts_exist_in_json_schema() {
    let schema = Config::json_schema();
    assert!(
        schema_contains_path(&schema, "ui.show_light_mode_toasts"),
        "schema missing light mode toast preference"
    );
}

#[test]
fn share_tool_color_exists_in_json_schema() {
    let schema = Config::json_schema();
    assert!(
        schema_contains_path(&schema, "drawing.share_tool_color"),
        "schema missing shared tool color preference"
    );
}

#[test]
fn interactive_region_capture_keybinding_exists_in_json_schema() {
    let schema = Config::json_schema();
    assert!(
        schema_contains_path(&schema, "keybindings.capture_region_interactive"),
        "schema missing interactive region capture keybinding"
    );
}

fn schema_contains_path(schema: &serde_json::Value, path: &str) -> bool {
    let mut node = schema;
    for segment in path.split('.') {
        node = resolve_schema_ref(schema, node);
        let Some(property) = node
            .get("properties")
            .and_then(|properties| properties.get(segment))
        else {
            return false;
        };
        node = property;
    }
    true
}

fn resolve_schema_ref<'a>(
    schema: &'a serde_json::Value,
    node: &'a serde_json::Value,
) -> &'a serde_json::Value {
    let Some(reference) = node.get("$ref").and_then(|value| value.as_str()) else {
        return node;
    };
    reference
        .strip_prefix('#')
        .and_then(|pointer| schema.pointer(pointer))
        .unwrap_or(node)
}
