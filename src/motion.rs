#[cfg(windows)]
pub fn system_reduced_motion() -> Option<bool> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(
            action: u32,
            parameter: u32,
            value: *mut std::ffi::c_void,
            flags: u32,
        ) -> i32;
    }
    let mut enabled = 1i32;
    // SPI_GETCLIENTAREAANIMATION only reads a BOOL into this live stack value.
    // https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-systemparametersinfow
    let success = unsafe { SystemParametersInfoW(0x1042, 0, (&mut enabled as *mut i32).cast(), 0) };
    (success != 0).then_some(enabled == 0)
}
#[cfg(target_os = "linux")]
pub fn system_reduced_motion() -> Option<bool> {
    if !std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .any(|name| name.eq_ignore_ascii_case("GNOME"))
    {
        return None;
    }
    use std::{
        io::Read,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    let mut child = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut bytes = Vec::new();
                child
                    .stdout
                    .take()?
                    .take(129)
                    .read_to_end(&mut bytes)
                    .ok()?;
                if bytes.len() > 128 {
                    return None;
                }
                return gnome_value(std::str::from_utf8(&bytes).ok()?);
            }
            Ok(None) if start.elapsed() < Duration::from_secs(2) => {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn system_reduced_motion() -> Option<bool> {
    None
}
#[cfg(any(test, target_os = "linux"))]
fn gnome_value(value: &str) -> Option<bool> {
    match value.trim() {
        "false" => Some(true),
        "true" => Some(false),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn unavailable_or_invalid_policy_is_distinct_from_animations_enabled() {
        assert_eq!(super::gnome_value("false\n"), Some(true));
        assert_eq!(super::gnome_value(" true "), Some(false));
        assert_eq!(super::gnome_value("unknown"), None);
    }
    #[cfg(windows)]
    #[test]
    fn windows_animation_policy_is_readable_without_changing_system_settings() {
        assert!(super::system_reduced_motion().is_some());
    }
}
