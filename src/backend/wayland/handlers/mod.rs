// Aggregates smithay handler implementations split across focused submodules and
// wires them to `WaylandState` via the delegate macros.
use smithay_client_toolkit::{
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_pointer,
    delegate_pointer_constraints, delegate_registry, delegate_relative_pointer, delegate_seat,
    delegate_shm, delegate_touch, delegate_xdg_shell, delegate_xdg_window,
};

use wayland_client::delegate_noop;
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

use super::state::WaylandState;

delegate_compositor!(WaylandState);
delegate_output!(WaylandState);
delegate_shm!(WaylandState);
delegate_layer!(WaylandState);
delegate_seat!(WaylandState);
delegate_keyboard!(WaylandState);
delegate_pointer!(WaylandState);
delegate_touch!(WaylandState);
delegate_pointer_constraints!(WaylandState);
delegate_relative_pointer!(WaylandState);
delegate_registry!(WaylandState);
delegate_xdg_shell!(WaylandState);
delegate_xdg_window!(WaylandState);
delegate_noop!(WaylandState: ZwlrVirtualPointerManagerV1);
delegate_noop!(WaylandState: ZwlrVirtualPointerV1);
delegate_noop!(WaylandState: OrgKdeKwinFakeInput);

mod activation;
mod buffer;
mod compositor;
mod ext_image_copy;
pub(in crate::backend::wayland) mod keyboard;
mod layer;
mod output;
mod pointer;
mod pointer_constraints;
mod registry;
mod relative_pointer;
mod route;
mod screencopy;
mod seat;
mod shm;
#[cfg(feature = "tablet-input")]
mod tablet;
mod text_input;
mod touch;
mod xdg;

#[cfg(test)]
pub(in crate::backend::wayland) mod test_support;
