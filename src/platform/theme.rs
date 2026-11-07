//! Pure-Rust desktop theme detection.
//!
//! Resolves the user's "system" colour preference (dark/light) without shelling
//! out to `gdbus` or `gsettings`. On Linux we call the XDG desktop portal
//! directly over D-Bus (via zbus), then fall back to reading GNOME's
//! `settings.ini` from disk. Non-Linux desktops report no preference, so the
//! caller falls back to its own default.

/// Return the effective colour scheme from the desktop: `Some("dark")`,
/// `Some("light")`, or `None` when the desktop expresses no preference.
///
/// On Linux the portal is the authoritative source; when the portal is absent
/// (or the desktop has no preference), GNOME's settings.ini is consulted.
#[cfg(target_os = "linux")]
pub fn system_color_scheme() -> Option<&'static str> {
    portal_color_scheme().or_else(gtk_settings_ini_scheme)
}

/// Non-Linux desktops: no portable "system" detection here; report no
/// preference so the caller falls back to its default.
#[cfg(not(target_os = "linux"))]
pub fn system_color_scheme() -> Option<&'static str> {
    None
}

/// Ask the XDG desktop portal (org.freedesktop.portal.Settings.ReadOne) for
/// the `color-scheme` preference, talking to the session bus directly via
/// zbus — no `gdbus` subprocess.
///
/// The portal returns a single variant value: 0 = no preference, 1 = dark,
/// 2 = light. Zero must not be mistaken for dark — that is exactly the bug
/// that made the app open dark right after the user had chosen light.
#[cfg(target_os = "linux")]
fn portal_color_scheme() -> Option<&'static str> {
    let conn = zbus::blocking::Connection::session().ok()?;
    let reply = conn
        .call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Settings"),
            "ReadOne",
            &("org.freedesktop.appearance", "color-scheme"),
        )
        .ok()?;
    // ReadOne returns the value directly as a variant.
    let body = reply.body();
    let value: zbus::zvariant::Value = body.deserialize().ok()?;
    match value {
        zbus::zvariant::Value::U32(1) => Some("dark"),
        zbus::zvariant::Value::U32(2) => Some("light"),
        _ => None,
    }
}

/// Fallback for desktops without a portal: read GNOME's colour preference from
/// `~/.config/gtk-3.0/settings.ini` directly off disk. This covers the common
/// `gtk-application-prefer-dark-theme=1` key.
#[cfg(target_os = "linux")]
fn gtk_settings_ini_scheme() -> Option<&'static str> {
    let path = dirs::config_dir()?.join("gtk-3.0").join("settings.ini");
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("gtk-application-prefer-dark-theme=") {
            return if v.trim() == "1" {
                Some("dark")
            } else {
                Some("light")
            };
        }
    }
    // Older desktops encode the preference in the theme name instead.
    for line in text.lines() {
        let line = line.trim().to_lowercase();
        if let Some(v) = line.strip_prefix("gtk-theme-name=") {
            if v.contains("dark") {
                return Some("dark");
            }
            if v.contains("light") {
                return Some("light");
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_scheme_is_light_or_dark_or_none() {
        match system_color_scheme() {
            Some("dark") | Some("light") | None => {}
            other => panic!("unexpected scheme: {other:?}"),
        }
    }
}
