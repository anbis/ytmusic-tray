//! Checks for the external tools the app runs as subprocesses.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub const REQUIRED: [&str; 2] = ["yt-dlp", "deno"];

/// PATH for subprocesses, fixed: Homebrew's prefixes (an `.app` started from Finder has no shell
/// PATH) and the system folders. The caller's PATH is not passed on.
pub fn subprocess_path() -> String {
    "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin".to_string()
}

/// The tool's real file, if this user or root owns it and nobody else can change it: the tool
/// receives the session's cookies.
pub fn trusted_tool(name: &str, path: &str) -> Result<PathBuf, String> {
    let found = find_in_path(name, path).ok_or_else(|| crate::i18n::trf!("{name} не встановлено", "{name} is not installed"))?;
    let real = found.canonicalize().map_err(|e| e.to_string())?;
    let meta = std::fs::metadata(&real).map_err(|e| e.to_string())?;
    // SAFETY: getuid has no preconditions and cannot fail.
    let uid = unsafe { libc::getuid() };
    if (meta.uid() != uid && meta.uid() != 0) || meta.mode() & 0o022 != 0 {
        return Err(crate::i18n::trf!("{name} може змінювати інший користувач ({}); перевстановіть його", "{name} can be changed by another user ({}); reinstall it", real.display()));
    }
    Ok(real)
}

pub fn find_in_path(name: &str, path: &str) -> Option<PathBuf> {
    path.split(':')
        .filter(|dir| !dir.is_empty())
        .map(|dir| Path::new(dir).join(name))
        .find(|candidate| candidate.is_file())
}

/// Required tools not found on `path`, in `REQUIRED` order.
pub fn missing_tools(path: &str) -> Vec<&'static str> {
    REQUIRED.into_iter().filter(|tool| find_in_path(tool, path).is_none()).collect()
}

pub fn install_command(tool: &str) -> String {
    format!("brew install {tool}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_others_can_change_is_not_trusted() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("yt-dlp");
        std::fs::write(&tool, b"").unwrap();
        let path = dir.path().to_string_lossy().to_string();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(trusted_tool("yt-dlp", &path).unwrap(), tool.canonicalize().unwrap());
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(trusted_tool("yt-dlp", &path).is_err());
        assert!(trusted_tool("deno", &path).is_err());
    }

    #[test]
    fn reports_tools_missing_from_path() {
        let dir = std::env::temp_dir().join(format!("ytm-tools-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("deno"), b"").unwrap();
        let path = format!("{}:/nonexistent", dir.display());

        assert_eq!(missing_tools(&path), vec!["yt-dlp"]);
        assert_eq!(install_command("yt-dlp"), "brew install yt-dlp");

        std::fs::write(dir.join("yt-dlp"), b"").unwrap();
        assert!(missing_tools(&path).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
