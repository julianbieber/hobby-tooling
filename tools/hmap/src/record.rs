//! What a map remembers about itself beside its pages: the directory it describes and the
//! account its agent runs on.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::session::Account;

const FILE: &str = "map.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub dir: PathBuf,
    pub account: Account,
}

impl Record {
    /// The record of the map at `location`; none when it has none that can be read.
    pub fn read(location: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(location.join(FILE)).ok()?;
        let value: Value = serde_json::from_str(&text).ok()?;
        let field = |name: &str| value.get(name).and_then(Value::as_str);
        Some(Record {
            dir: from_shown(field("dir")?),
            account: field("account")
                .and_then(Account::from_name)
                .unwrap_or_default(),
        })
    }

    /// Writes the record of the map at `location`, replacing the one there. A directory
    /// under the home directory is stored relative to it, so the record holds on another
    /// machine too.
    pub fn write(&self, location: &Path) -> Result<(), String> {
        let value = json!({ "dir": shown(&self.dir), "account": self.account.name() });
        let file = location.join(FILE);
        std::fs::write(&file, format!("{value:#}\n"))
            .map_err(|e| format!("{}: {e}", file.display()))
    }
}

/// `path` as a person writes it, with `~` for the home directory.
pub fn shown(path: &Path) -> String {
    let inside = std::env::home_dir().and_then(|home| path.strip_prefix(home).ok());
    match inside {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// The path that `text` stands for, where a leading `~` is the home directory.
pub fn from_shown(text: &str) -> PathBuf {
    let rest = match text.strip_prefix('~') {
        Some("") => Some(""),
        Some(rest) => rest.strip_prefix('/'),
        None => None,
    };
    match (rest, std::env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_directory_under_home_is_stored_without_the_home_directory() {
        let location = std::env::temp_dir().join(format!("hmap-record-{}", std::process::id()));
        std::fs::create_dir_all(&location).unwrap();
        assert_eq!(Record::read(&location), None);
        let record = Record {
            dir: std::env::home_dir().unwrap().join("code/city"),
            account: Account::Work,
        };
        record.write(&location).unwrap();
        let text = std::fs::read_to_string(location.join(FILE)).unwrap();
        assert!(text.contains("\"~/code/city\""));
        assert_eq!(Record::read(&location), Some(record));
        std::fs::remove_dir_all(&location).unwrap();
    }

    #[test]
    fn a_name_that_starts_with_a_tilde_is_not_the_home_directory() {
        assert_eq!(from_shown("~x/y"), PathBuf::from("~x/y"));
        assert_eq!(shown(Path::new("/srv/a")), "/srv/a");
    }
}
