use anyhow::Result;
use log::{info, warn};
use smithay_client_toolkit::globals::ProvidesBoundGlobal;
use std::env;
use std::path::Path;

use crate::backend::wayland::runtime_ui_state::ToolbarRuntimeState;
use crate::backend::wayland::session::PersistenceController;
use crate::draw::TextMeasurer;
use crate::input::state::{Toast, ToastPriority};
use crate::palette_recents::{PaletteRecentsStore, PaletteRecentsWriter};
use crate::ui::toolbar::{RuntimeUiPersistenceMode, RuntimeUiPersistenceSnapshot};
use crate::ui_text::UiTextEngine;
use crate::{env_vars, launch_environment, paths};

use super::super::state::{PointerInjector, WaylandState, WaylandStateInit};
use super::WaylandBackend;
use super::runtime_wake::RuntimeWakeSource;
use super::setup::WaylandSetup;
use crate::backend::wayland::portal_capture::portal_freeze_fallback;
use crate::backend::wayland::session::{SessionHome, SessionLaunch, session_target};
use crate::capture::CaptureManager;
use crate::config::Config;
use crate::env_vars::{DESKTOP_SESSION_ENV, XDG_CURRENT_DESKTOP_ENV, XDG_SESSION_DESKTOP_ENV};
use crate::input::InputState;
use crate::input::state::{CompositorCapabilities, DesktopEnvironment, ShellMode};
use crate::onboarding::OnboardingStore;

mod config;
mod output;
mod session;
#[cfg(feature = "tablet-input")]
mod tablet;

pub(super) struct BackendRuntime {
    pub(super) conn: wayland_client::Connection,
    pub(super) event_queue: wayland_client::EventQueue<WaylandState>,
    pub(super) qh: wayland_client::QueueHandle<WaylandState>,
    pub(super) state: WaylandState,
    // Declared after state so the persistence controller and worker are dropped
    // before the last runtime-owned wake source during startup-error unwinding.
    pub(super) runtime_wake: RuntimeWakeSource,
}

pub(super) fn init_state(backend: &WaylandBackend, setup: WaylandSetup) -> Result<BackendRuntime> {
    let config::LoadedConfig {
        config,
        source,
        exit_after_capture_mode,
        keybindings,
        load_failure,
    } = config::load(backend.exit_after_capture_mode);
    let config_dir = Config::config_directory_from_source(&source)?;
    let session_config_failed = load_failure
        .as_ref()
        .is_some_and(|failure| failure.section_failed("session"));
    let launch = SessionLaunch::from_environment(backend.named_session_file.as_deref());
    let home_options = session::home_session_options(&config, &config_dir, &launch);
    if let Some(preferred) = &launch.preferred {
        info!("Continuing remembered session {}", preferred.display());
    }
    let session_options = session::build_session_options(
        &config,
        &config_dir,
        launch
            .preferred
            .clone()
            .or_else(|| backend.named_session_file.clone()),
    );
    let session_home = SessionHome::new(
        launch,
        home_options,
        session_target(session_options.as_ref()),
    );
    let runtime_wake = RuntimeWakeSource::try_new()
        .map_err(|err| anyhow::anyhow!("failed to create runtime wake descriptor: {err}"))?;
    let persistence = PersistenceController::start(runtime_wake.handle())?;
    let output_prefs = output::resolve(&config);

    #[cfg(feature = "tablet-input")]
    let tablet_manager = tablet::bind_tablet_manager(&setup, &config);
    let pointer_injector = config
        .ui
        .scroll_passthrough
        .then(|| PointerInjector::bind(&setup.globals, &setup.qh))
        .flatten();

    let mut input_state = InputState::from_config(&config);
    config::notify_config_load_failure(
        &mut input_state,
        backend.tokio_runtime.handle(),
        load_failure.as_ref(),
    );
    config::notify_invalid_keybindings(
        &mut input_state,
        backend.tokio_runtime.handle(),
        &keybindings.invalid_keybindings,
    );
    config::notify_keybinding_conflicts(
        &mut input_state,
        backend.tokio_runtime.handle(),
        &keybindings.keybinding_conflicts,
    );
    let ui_text = UiTextEngine::default();
    let text_measurer = TextMeasurer::default();
    let runtime_ui_path = paths::runtime_ui_state_file();
    let (runtime_ui, runtime_ui_unavailable) = match ToolbarRuntimeState::start(
        &config,
        &input_state,
        &runtime_ui_path,
        runtime_wake.handle(),
    ) {
        Ok(runtime_ui) => {
            runtime_ui.apply_startup_state(&ui_text, &text_measurer, &mut input_state);
            (Some(runtime_ui), None)
        }
        Err(error) => {
            warn!(
                "Runtime UI persistence is unavailable at {}: {error:#}",
                runtime_ui_path.display()
            );
            (
                None,
                Some(runtime_ui_unavailable_snapshot(&runtime_ui_path, &error)),
            )
        }
    };
    input_state.set_session_preflight_options(session_options.clone());
    let screencopy_supported = setup.screencopy_manager.is_some();
    let image_copy_capture_supported = setup.ext_image_copy_managers.is_some();
    let direct_capture_supported = screencopy_supported || image_copy_capture_supported;
    let portal_freeze_supported =
        portal_freeze_fallback(&backend.tokio_runtime, direct_capture_supported);
    let frozen_supported = direct_capture_supported || portal_freeze_supported;
    let tokio_handle = backend.tokio_runtime.handle().clone();
    // Read from the launch environment: a linked GTK 4.16 or later unsets the
    // token from the live environment before `main`.
    let startup_activation_token = launch_environment::startup_activation_token();
    if startup_activation_token.is_some() {
        info!("Received startup activation token from launcher environment");
    }

    // Set compositor capabilities based on detected Wayland protocols
    input_state.compositor_capabilities = CompositorCapabilities {
        layer_shell: setup.layer_shell_available,
        screencopy: screencopy_supported,
        image_copy_capture: image_copy_capture_supported,
        freeze_capture: frozen_supported,
        pointer_constraints: setup
            .state_globals
            .pointer_constraints()
            .bound_global()
            .is_ok(),
        desktop_environment: desktop_environment_from_env(),
        shell_mode: if setup.layer_shell_available {
            ShellMode::LayerShell
        } else if setup.state_globals.xdg_shell().is_some() {
            ShellMode::XdgFallback
        } else {
            ShellMode::Unknown
        },
    };

    let mut onboarding = OnboardingStore::load();
    let onboarding_save = onboarding.begin_session(config.ui.show_onboarding_hints);
    if let Err(error) = &onboarding_save
        && config.ui.show_onboarding_hints
    {
        input_state.push_toast(
            ToastPriority::Critical,
            "onboarding.persistence",
            Toast::warning(format!(
                "Automatic guidance is off because onboarding progress could not be saved: {error}"
            )),
        );
    }
    config::notify_skipped_default_shortcuts(
        &mut input_state,
        backend.tokio_runtime.handle(),
        &mut onboarding,
        &keybindings.skipped_default_shortcuts,
    );

    // Seed the palette's recent-commands history from its persisted store.
    let palette_recents_store = PaletteRecentsStore::load();
    input_state.set_command_palette_recents(palette_recents_store.recents().to_vec());
    // Only a daemon-launched overlay child carries its generation.
    input_state.set_context_menu_exit_hides_overlay(
        env::var_os(env_vars::OVERLAY_CHILD_GENERATION_ENV).is_some(),
    );
    let palette_recents = PaletteRecentsWriter::new(palette_recents_store);

    apply_initial_mode(backend, &config, &mut input_state, &text_measurer);

    let capture_wake = runtime_wake.handle();
    let capture_manager =
        CaptureManager::with_completion_notifier(backend.tokio_runtime.handle(), move || {
            if let Err(err) = capture_wake.wake() {
                log::error!("Failed to wake runtime for capture completion: {err}");
            }
        });
    info!("Capture manager initialized");

    let freeze_on_start = if backend.freeze_on_start && !frozen_supported {
        warn!(
            "Frozen mode unavailable: no direct capture backend and no screenshot portal backend; ignoring --freeze"
        );
        false
    } else {
        backend.freeze_on_start
    };

    let mut state = WaylandState::new(WaylandStateInit {
        ui_text,
        text_measurer,
        globals: setup.state_globals,
        config,
        input_state,
        startup_activation_token,
        onboarding,
        palette_recents,
        capture_manager,
        session_options,
        session_home,
        session_config_failed,
        persistence,
        runtime_ui,
        runtime_ui_unavailable,
        runtime_wake: runtime_wake.handle(),
        tokio_handle,
        exit_after_capture_mode,
        frozen_enabled: frozen_supported,
        preferred_output_identity: output_prefs.preferred_output_identity,
        xdg_fullscreen: output_prefs.xdg_fullscreen,
        main_surface_uses_overlay_layer: output_prefs.main_surface_uses_overlay_layer,
        pending_freeze_on_start: freeze_on_start,
        screencopy_manager: setup.screencopy_manager,
        ext_image_copy_managers: setup.ext_image_copy_managers,
        portal_freeze_supported,
        text_input_manager: setup.text_input_manager,
        pointer_injector,
        #[cfg(feature = "tablet-input")]
        tablet_manager,
    });

    // A continued remembered session is reported before the daemon sees this
    // overlay ready, so it never mistakes the overlay for being at home.
    state.report_session_to_daemon();
    // Decide the toolbar frontend before the first visibility sync so the
    // built-in surfaces are never created just to be torn down when the
    // GTK bars take over.
    state.spawn_gtk_toolbar_if_selected(runtime_wake.handle());
    // Ensure pinned toolbars are created immediately if visible on startup.
    state.sync_toolbar_visibility(&setup.qh);
    Ok(BackendRuntime {
        conn: setup.conn,
        event_queue: setup.event_queue,
        qh: setup.qh,
        state,
        runtime_wake,
    })
}

fn runtime_ui_unavailable_snapshot(
    path: &Path,
    error: &anyhow::Error,
) -> RuntimeUiPersistenceSnapshot {
    RuntimeUiPersistenceSnapshot {
        path: path.to_path_buf(),
        mode: RuntimeUiPersistenceMode::Unavailable,
        detail: Some(format!(
            "Runtime preference persistence could not start: {error:#}. Runtime-only toolbar and board changes apply only to this process."
        )),
        recovery_artifacts: Vec::new(),
    }
}

fn apply_initial_mode(
    backend: &WaylandBackend,
    _config: &Config,
    input_state: &mut InputState,
    measurer: &TextMeasurer,
) {
    // Apply initial board from CLI (if provided).
    if let Some(initial_id) = backend.initial_mode.clone() {
        if input_state.boards.has_board(&initial_id) {
            info!("Starting on board '{initial_id}'");
            input_state.switch_board_force_with_measurer(measurer, &initial_id);
        } else if !initial_id.is_empty() {
            warn!("Requested board '{initial_id}' not found; using default");
        }
    }
}

fn desktop_environment_from_env() -> DesktopEnvironment {
    desktop_environment_from_values(
        &env::var(XDG_CURRENT_DESKTOP_ENV).unwrap_or_default(),
        &[
            env::var(XDG_SESSION_DESKTOP_ENV).unwrap_or_default(),
            env::var(DESKTOP_SESSION_ENV).unwrap_or_default(),
        ],
    )
}

/// Classifies the session. COSMIC needs `XDG_CURRENT_DESKTOP` to start with
/// `COSMIC`, as COSMIC's session sets it: xdg-desktop-portal picks its
/// backend from those names in order, and the screenshot rules rely on
/// COSMIC's portal.
fn desktop_environment_from_values(
    current_desktop: &str,
    session_values: &[String],
) -> DesktopEnvironment {
    let leads_with_cosmic = current_desktop
        .split(':')
        .next()
        .is_some_and(|name| name.trim().eq_ignore_ascii_case("COSMIC"));
    let mentions_gnome = [current_desktop]
        .into_iter()
        .chain(session_values.iter().map(String::as_str))
        .any(|value| value.to_ascii_uppercase().contains("GNOME"));

    if leads_with_cosmic {
        DesktopEnvironment::Cosmic
    } else if mentions_gnome {
        DesktopEnvironment::Gnome
    } else {
        DesktopEnvironment::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_environment_names_gnome_and_cosmic_sessions() {
        let detect = |current: &str, session: [&str; 2]| {
            desktop_environment_from_values(current, &session.map(str::to_string))
        };

        assert_eq!(
            detect("ubuntu:GNOME", ["ubuntu", "ubuntu"]),
            DesktopEnvironment::Gnome,
            "GNOME is still found anywhere in the session variables"
        );
        assert_eq!(
            detect("COSMIC", ["COSMIC", "gnome"]),
            DesktopEnvironment::Cosmic,
            "the portal follows XDG_CURRENT_DESKTOP, not DESKTOP_SESSION"
        );
        assert_eq!(
            detect("COSMIC:GNOME", ["", ""]),
            DesktopEnvironment::Cosmic,
            "the first desktop name chooses the portal backend"
        );
        assert_eq!(
            detect("GNOME:COSMIC", ["", ""]),
            DesktopEnvironment::Gnome,
            "a later COSMIC name does not choose COSMIC's portal"
        );
        assert_eq!(
            detect("KDE", ["plasma", "cosmic"]),
            DesktopEnvironment::Unknown,
            "COSMIC outside XDG_CURRENT_DESKTOP does not count"
        );
        assert_eq!(
            detect("not-cosmic", ["", ""]),
            DesktopEnvironment::Unknown,
            "COSMIC must be a whole desktop name"
        );
    }

    #[test]
    fn runtime_ui_start_failure_remains_visible_to_toolbar_frontends() {
        let path = Path::new("/isolated/runtime-ui.toml");
        let snapshot = runtime_ui_unavailable_snapshot(
            path,
            &anyhow::anyhow!("writer channel could not start"),
        );

        assert_eq!(snapshot.path, path);
        assert_eq!(snapshot.mode, RuntimeUiPersistenceMode::Unavailable);
        let detail = snapshot.detail.expect("startup failure detail");
        assert!(detail.contains("writer channel could not start"));
        assert!(
            detail.contains("Runtime-only toolbar and board changes apply only to this process")
        );
        assert!(snapshot.recovery_artifacts.is_empty());
    }
}
