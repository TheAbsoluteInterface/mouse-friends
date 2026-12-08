//! Shared paths for this edition. Never fall back to an experimental install.
use std::{env, io, path::PathBuf};

pub const SERVICE: &str = "mouse-friends.service";

fn absolute_env(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

pub fn config() -> PathBuf {
    if let Some(path) = absolute_env("MOUSE_FRIENDS_CONFIG") {
        return path;
    }
    let base = absolute_env("XDG_CONFIG_HOME")
        .or_else(|| absolute_env("HOME").map(|path| path.join(".config")))
        .expect("Set HOME or XDG_CONFIG_HOME");
    base.join("mouse-friends/settings.json")
}

pub fn state() -> io::Result<PathBuf> {
    absolute_env("XDG_RUNTIME_DIR")
        .filter(|path| path.is_dir())
        .map(|path| path.join("mouse-friends.json"))
        .ok_or_else(|| {
            io::Error::other("Mouse Friends needs XDG_RUNTIME_DIR from your login session")
        })
}

pub fn socket() -> io::Result<PathBuf> {
    Ok(state()?.with_extension("sock"))
}
