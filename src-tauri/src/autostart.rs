use crate::error::Result;
use std::fs;
use std::path::{Path, PathBuf};

pub fn autostart_path() -> PathBuf {
    config_home().join("autostart").join("intend.desktop")
}

pub fn config_home() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
        let path = PathBuf::from(dir);
        if path.is_absolute() {
            return path;
        }
    }
    home_dir()
        .map(|home| home.join(".config"))
        .unwrap_or_else(|| PathBuf::from(".config"))
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

pub fn apply(enabled: bool) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        apply_at(&autostart_path(), enabled)
    }
    #[cfg(target_os = "macos")]
    {
        apply_macos(enabled)
    }
    #[cfg(target_os = "windows")]
    {
        apply_windows(enabled)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = enabled;
        Ok(())
    }
}

pub fn apply_at(path: &Path, enabled: bool) -> Result<()> {
    if enabled {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, desktop_entry()?)?;
        Ok(())
    } else if path.exists() {
        fs::remove_file(path)?;
        Ok(())
    } else {
        Ok(())
    }
}

fn desktop_entry() -> Result<String> {
    let exe = std::env::current_exe()?;
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Intend\n\
         Comment=Look up before the next tab.\n\
         Exec={} --background\n\
         Icon=intend\n\
         Terminal=false\n\
         Categories=Utility;\n\
         StartupNotify=false\n\
         X-GNOME-Autostart-enabled=true\n",
        desktop_exec(&exe)
    ))
}

pub fn desktop_exec(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let escaped = raw
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('%', "%%")
        .replace('$', "\\$");
    if escaped
        .chars()
        .any(|ch| ch.is_whitespace() || matches!(ch, '"' | '\\' | '`' | '%' | '$'))
        || raw.chars().any(|ch| matches!(ch, '%' | '$'))
    {
        format!("\"{escaped}\"")
    } else {
        escaped
    }
}

#[cfg(target_os = "macos")]
fn apply_macos(enabled: bool) -> Result<()> {
    let home = home_dir()
        .ok_or_else(|| crate::error::IntendError::Message("Missing home folder.".into()))?;
    let path = home
        .join("Library")
        .join("LaunchAgents")
        .join("app.intend.desktop.plist");
    if enabled {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, launch_agent_plist()?)?;
        Ok(())
    } else if path.exists() {
        fs::remove_file(&path)?;
        Ok(())
    } else {
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn launch_agent_plist() -> Result<String> {
    let exe = std::env::current_exe()?;
    let exe = xml_escape(&exe.to_string_lossy());
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         <key>Label</key><string>app.intend.desktop</string>\n\
         <key>ProgramArguments</key>\n\
         <array>\n\
         <string>{exe}</string>\n\
         <string>--background</string>\n\
         </array>\n\
         <key>RunAtLoad</key><true/>\n\
         </dict>\n\
         </plist>\n"
    ))
}

#[cfg(target_os = "macos")]
fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(target_os = "windows")]
fn apply_windows(enabled: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    let value = format!("\"{}\" --background", exe.display());
    if enabled {
        let status = std::process::Command::new("reg")
            .args([
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "Intend",
                "/t",
                "REG_SZ",
                "/d",
                &value,
                "/f",
            ])
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(crate::error::IntendError::Message(
                "Could not set launch at login.".into(),
            ))
        }
    } else {
        let _ = std::process::Command::new("reg")
            .args([
                "delete",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "Intend",
                "/f",
            ])
            .status();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_removes_the_autostart_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autostart").join("intend.desktop");
        apply_at(&path, true).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("Type=Application"));
        assert!(text.contains("Name=Intend"));
        assert!(text.contains("Exec="));
        assert!(text.contains("--background"));
        apply_at(&path, false).unwrap();
        assert!(!path.exists());
        apply_at(&path, false).unwrap();
    }

    #[test]
    fn exec_escapes_percent_and_dollar() {
        let quoted = desktop_exec(Path::new("/tmp/Intend App/intend"));
        assert!(quoted.starts_with('"'));
        assert_eq!(
            desktop_exec(Path::new("/opt/intend%1")),
            "\"/opt/intend%%1\""
        );
        assert_eq!(
            desktop_exec(Path::new("/opt/intend$x")),
            "\"/opt/intend\\$x\""
        );
    }
}
