//! Atomic JSON persistence for team configs.

use crate::team::Team;
use std::path::{Path, PathBuf};

/// Default state path under XDG state dir.
pub fn default_state_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME").unwrap_or_default();
            PathBuf::from(home).join(".local/state")
        });
    base.join("sigmaos-team").join("teams.json")
}

/// Errors loading/saving state.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// Filesystem error.
    #[error("{path}: {source}")]
    Io {
        /// Path involved.
        path: String,
        /// Underlying error.
        source: std::io::Error,
    },
    /// JSON error.
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}

/// Load all teams; missing file yields an empty map.
pub fn load(path: &Path) -> Result<Vec<Team>, StoreError> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(serde_json::from_str(&text)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(source) => Err(StoreError::Io {
            path: path.display().to_string(),
            source,
        }),
    }
}

/// Atomically save teams (tmp file + rename).
pub fn save(path: &Path, teams: &[Team]) -> Result<(), StoreError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| StoreError::Io {
            path: dir.display().to_string(),
            source: e,
        })?;
    }
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(teams)?;
    std::fs::write(&tmp, text).map_err(|e| StoreError::Io {
        path: tmp.display().to_string(),
        source: e,
    })?;
    std::fs::rename(&tmp, path).map_err(|e| StoreError::Io {
        path: path.display().to_string(),
        source: e,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::team::{Link, LinkWatch, Runner};

    #[test]
    fn roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("teams.json");
        let mut t = Team::new("team0", Runner::Lacp, LinkWatch::Ethtool);
        t.add_port("eth0").unwrap();
        t.set_link("eth0", Link::Up).unwrap();
        save(&f, &[t]).unwrap();
        let back = load(&f).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].name, "team0");
        assert_eq!(back[0].ports[0].link, Link::Up);
    }

    #[test]
    fn missing_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load(&dir.path().join("nope.json")).unwrap().is_empty());
    }
}
