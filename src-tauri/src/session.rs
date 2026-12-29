//! Desktop session facts the adapter uses for placement and keep-above.

pub fn is_wayland() -> bool {
    #[cfg(target_os = "linux")]
    {
        is_wayland_for(
            std::env::var("GDK_BACKEND").ok().as_deref(),
            std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

pub fn is_wayland_for(
    gdk_backend: Option<&str>,
    session_type: Option<&str>,
    wayland_display: bool,
) -> bool {
    if let Some(backend) = gdk_backend {
        let parts: Vec<&str> = backend.split(',').map(str::trim).collect();
        if parts.contains(&"x11") && !parts.contains(&"wayland") {
            return false;
        }
        if parts.contains(&"wayland") {
            return true;
        }
    }
    matches!(session_type, Some("wayland")) || wayland_display
}

/// X11 can report and restore window coordinates. Wayland cannot.
pub fn can_remember_position() -> bool {
    #[cfg(target_os = "linux")]
    {
        can_remember_position_for(
            std::env::var("GDK_BACKEND").ok().as_deref(),
            std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

pub fn can_remember_position_for(
    gdk_backend: Option<&str>,
    session_type: Option<&str>,
    wayland_display: bool,
) -> bool {
    !is_wayland_for(gdk_backend, session_type, wayland_display)
}

/// Always-on-top is reliable on X11. Ordinary Wayland windows cannot keep above.
pub fn keep_above_supported() -> bool {
    #[cfg(target_os = "linux")]
    {
        keep_above_supported_for(
            std::env::var("GDK_BACKEND").ok().as_deref(),
            std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

pub fn keep_above_supported_for(
    gdk_backend: Option<&str>,
    session_type: Option<&str>,
    wayland_display: bool,
) -> bool {
    !is_wayland_for(gdk_backend, session_type, wayland_display)
}

/// GNOME Wayland cannot place or keep a window above others. Prefer XWayland
/// unless the user already chose a GDK backend or asked for native Wayland.
pub fn should_force_x11_backend(
    native_wayland: Option<&str>,
    gdk_backend: Option<&str>,
    session_type: Option<&str>,
    wayland_display: bool,
    current_desktop: Option<&str>,
    session_desktop: Option<&str>,
    display: Option<&str>,
) -> bool {
    if native_wayland == Some("1") {
        return false;
    }
    if gdk_backend.is_some() {
        return false;
    }
    if display.map(str::is_empty).unwrap_or(true) {
        return false;
    }
    if !is_wayland_for(None, session_type, wayland_display) {
        return false;
    }
    is_gnome_desktop(current_desktop, session_desktop)
}

pub fn is_gnome_desktop(current_desktop: Option<&str>, session_desktop: Option<&str>) -> bool {
    desktop_mentions_gnome(current_desktop) || desktop_mentions_gnome(session_desktop)
}

fn desktop_mentions_gnome(value: Option<&str>) -> bool {
    value
        .map(|text| {
            text.split([':', ';'])
                .any(|part| part.trim().eq_ignore_ascii_case("gnome"))
        })
        .unwrap_or(false)
}

/// Call before GTK starts. Leaves an existing `GDK_BACKEND` alone.
pub fn apply_x11_backend_if_needed() {
    #[cfg(target_os = "linux")]
    {
        if should_force_x11_backend(
            std::env::var("INTEND_NATIVE_WAYLAND").ok().as_deref(),
            std::env::var("GDK_BACKEND").ok().as_deref(),
            std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
            std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref(),
            std::env::var("XDG_SESSION_DESKTOP").ok().as_deref(),
            std::env::var("DISPLAY").ok().as_deref(),
        ) {
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }
}

/// Capture uses a rounded card. Transparency needs an ARGB visual.
pub fn capture_transparency_enabled(rgba_visual_available: bool) -> bool {
    rgba_visual_available
}

#[cfg(target_os = "linux")]
pub fn rgba_visual_available() -> bool {
    gtk::gdk::Screen::default()
        .and_then(|screen| screen.rgba_visual())
        .is_some()
}

#[cfg(not(target_os = "linux"))]
pub fn rgba_visual_available() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_never_restores_coordinates_or_offers_keep_above() {
        assert!(is_wayland_for(None, Some("wayland"), true));
        assert!(is_wayland_for(Some("wayland"), Some("wayland"), true));
        assert!(!can_remember_position_for(None, Some("wayland"), true));
        assert!(!keep_above_supported_for(None, Some("wayland"), true));
        assert!(!can_remember_position_for(
            Some("wayland"),
            Some("wayland"),
            true
        ));
        assert!(!keep_above_supported_for(
            Some("wayland"),
            Some("wayland"),
            true
        ));
    }

    #[test]
    fn x11_can_remember_position_and_keep_above() {
        assert!(!is_wayland_for(Some("x11"), Some("x11"), false));
        assert!(!is_wayland_for(Some("x11"), Some("wayland"), true));
        assert!(can_remember_position_for(Some("x11"), Some("x11"), false));
        assert!(keep_above_supported_for(Some("x11"), Some("x11"), false));
        assert!(can_remember_position_for(
            Some("x11"),
            Some("wayland"),
            true
        ));
        assert!(keep_above_supported_for(Some("x11"), Some("wayland"), true));
    }

    #[test]
    fn gnome_wayland_prefers_xwayland_unless_overridden() {
        assert!(should_force_x11_backend(
            None,
            None,
            Some("wayland"),
            true,
            Some("ubuntu:GNOME"),
            Some("gnome"),
            Some(":0"),
        ));
        assert!(!should_force_x11_backend(
            Some("1"),
            None,
            Some("wayland"),
            true,
            Some("GNOME"),
            None,
            Some(":0"),
        ));
        assert!(!should_force_x11_backend(
            None,
            Some("wayland"),
            Some("wayland"),
            true,
            Some("GNOME"),
            None,
            Some(":0"),
        ));
        assert!(!should_force_x11_backend(
            None,
            Some("x11"),
            Some("wayland"),
            true,
            Some("GNOME"),
            None,
            Some(":0"),
        ));
        assert!(!should_force_x11_backend(
            None,
            None,
            Some("x11"),
            false,
            Some("GNOME"),
            None,
            Some(":0"),
        ));
        assert!(!should_force_x11_backend(
            None,
            None,
            Some("wayland"),
            true,
            Some("KDE"),
            Some("plasma"),
            Some(":0"),
        ));
        assert!(!should_force_x11_backend(
            None,
            None,
            Some("wayland"),
            true,
            Some("GNOME"),
            None,
            None,
        ));
        assert!(!should_force_x11_backend(
            None,
            None,
            Some("wayland"),
            true,
            Some("GNOME"),
            None,
            Some(""),
        ));
    }

    #[test]
    fn forced_x11_backend_counts_as_x11_for_placement() {
        assert!(!is_wayland_for(Some("x11"), Some("wayland"), true));
        assert!(can_remember_position_for(
            Some("x11"),
            Some("wayland"),
            true
        ));
        assert!(keep_above_supported_for(Some("x11"), Some("wayland"), true));
    }

    #[test]
    fn capture_transparency_needs_an_argb_visual() {
        assert!(capture_transparency_enabled(true));
        assert!(!capture_transparency_enabled(false));
    }
}
