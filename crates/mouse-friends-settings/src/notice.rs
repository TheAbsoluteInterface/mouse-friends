//! The compatibility acknowledgement is UI-only, so daemon saves and resets never overwrite it.
use mouse_friends_core::settings;
use serde_json::{Value, json};
use std::{io, path::Path};

const KEY: &str = "hide_compatibility_notice";

pub fn is_hidden(path: &Path) -> bool {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .is_some_and(|document| document[KEY] == true)
}

pub fn set_hidden(path: &Path, hidden: bool) -> io::Result<()> {
    settings::save(path, &json!({ KEY: hidden }).as_object().unwrap().clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notice_defaults_to_showing_and_remembers_explicit_choices() {
        let dir = std::env::temp_dir().join(format!("mouse-friends-notice-{}", std::process::id()));
        let path = dir.join("interface.json");
        assert!(!is_hidden(&path));
        set_hidden(&path, true).unwrap();
        assert!(is_hidden(&path));
        set_hidden(&path, false).unwrap();
        assert!(!is_hidden(&path));
        std::fs::write(&path, b"invalid JSON").unwrap();
        assert!(!is_hidden(&path));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
