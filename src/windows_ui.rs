//! Recover the complete opaque software surface after Windows discards its pixels.
//! Keep both Slint implementation crates pinned to the same version as slint.
use anyhow::{anyhow, Result};
use i_slint_backend_winit::{
    winit::{
        event::{ElementState, WindowEvent},
        keyboard::{Key, NamedKey},
        window::WindowAttributes,
    },
    Backend, WinitWindowAccessor, WinitWindowEventResult,
};
use i_slint_core::{lengths::LogicalRect, window::WindowInner};

fn opaque_window(attrs: WindowAttributes) -> WindowAttributes {
    attrs.with_transparent(false)
}

pub fn install() -> Result<()> {
    let backend = Backend::builder()
        .with_window_attributes_hook(opaque_window)
        .build()
        .map_err(|e| anyhow!("Falha ao iniciar a janela do Windows: {e}"))?;
    slint::platform::set_platform(Box::new(backend))
        .map_err(|e| anyhow!("Falha ao configurar a janela: {e}"))
}

// A plain request_redraw can leave the software renderer's dirty region empty.
// Invalidate in logical units so fractional Windows scaling covers every edge.
pub(super) fn invalidate(window: &slint::Window) {
    let size = window.size();
    if size.width == 0 || size.height == 0 {
        return;
    }
    let logical = size.to_logical(window.scale_factor());
    let rect = LogicalRect::from_size(i_slint_core::lengths::logical_size_from_api(logical));
    WindowInner::from_pub(window)
        .window_adapter()
        .renderer()
        .mark_dirty_region(rect.into());
}

fn needs_refresh(event: &WindowEvent) -> bool {
    match event {
        WindowEvent::Focused(true)
        | WindowEvent::Occluded(false)
        | WindowEvent::ScaleFactorChanged { .. } => true,
        WindowEvent::Resized(size) => size.width > 0 && size.height > 0,
        WindowEvent::KeyboardInput { event, .. } => {
            event.state == ElementState::Pressed
                && !event.repeat
                && event.logical_key == Key::Named(NamedKey::F5)
        }
        _ => false,
    }
}

pub fn watch(window: &slint::Window) {
    // Wait for RedrawRequested: the event filter runs before Slint applies the
    // new dimensions. Coalesce focus, DPI and resize events into one repaint.
    let mut pending = true;
    window.on_winit_window_event(move |window, event| {
        if needs_refresh(event) {
            pending = true;
            window.request_redraw();
        } else if pending && matches!(event, WindowEvent::RedrawRequested) {
            pending = false;
            invalidate(window);
        }
        WinitWindowEventResult::Propagate
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_window_is_opaque() {
        assert!(!opaque_window(WindowAttributes::default().with_transparent(true)).transparent);
    }
    #[test]
    fn refreshes_after_restore_without_a_redraw_loop() {
        assert!(needs_refresh(&WindowEvent::Resized((1240, 790).into())));
        assert!(needs_refresh(&WindowEvent::Focused(true)));
        assert!(needs_refresh(&WindowEvent::Occluded(false)));
        assert!(!needs_refresh(&WindowEvent::Resized((0, 0).into())));
        assert!(!needs_refresh(&WindowEvent::Occluded(true)));
        assert!(!needs_refresh(&WindowEvent::RedrawRequested));
    }
}
