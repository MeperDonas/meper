//! Named session persistence and management.
//!
//! Each session has a data directory under `~/.config/meper/sessions/<name>/`
//! with a `manifest.json` containing metadata. The registry maintains a
//! global `sessions.json` index for fast listing.
//!
//! Socket paths are deterministic from the session name:
//! - Windows: `\\.\pipe\meper-{name}`
//! - Unix: `/tmp/meper-{name}`

use anyhow::Context;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Status of a named session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatus {
    Running,
    Stopped,
}

/// Metadata stored in a session's `manifest.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionManifest {
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub socket_path: String,
    pub pane_count: usize,
    pub status: SessionStatus,
}

/// Index entry in the global `sessions.json` registry file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionIndexEntry {
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub status: SessionStatus,
}

/// Manages named session directories, manifests, and a global index.
///
/// Sessions live under `{data_dir}/sessions/` with per-session
/// subdirectories. The global `sessions.json` provides quick listing
/// without scanning directories.
pub struct SessionRegistry {
    /// Base directory for all session data (e.g. `~/.config/meper/sessions`).
    sessions_dir: PathBuf,
}

impl SessionRegistry {
    /// Create a new registry rooted at the meper data directory.
    pub fn new(data_dir: &Path) -> Self {
        Self {
            sessions_dir: data_dir.join("sessions"),
        }
    }

    /// Ensure the sessions base directory exists.
    pub fn ensure_dirs(&self) -> anyhow::Result<()> {
        std::fs::create_dir_all(&self.sessions_dir)
            .with_context(|| format!("failed to create sessions dir: {}", self.sessions_dir.display()))?;
        Ok(())
    }

    /// Create a new session: write manifest, update global index.
    pub fn create(&self, name: &str) -> anyhow::Result<SessionManifest> {
        self.validate_name(name)?;
        self.ensure_dirs()?;

        let session_dir = self.session_dir(name);
        if session_dir.exists() {
            anyhow::bail!("session '{}' already exists", name);
        }
        std::fs::create_dir_all(&session_dir)
            .with_context(|| format!("failed to create session dir: {}", session_dir.display()))?;

        let socket_path = self.socket_path(name);
        let manifest = SessionManifest {
            name: name.to_string(),
            created_at: Utc::now(),
            socket_path: socket_path.clone(),
            pane_count: 0,
            status: SessionStatus::Running,
        };

        let manifest_path = self.manifest_path(name);
        let json = serde_json::to_string_pretty(&manifest)?;
        std::fs::write(&manifest_path, &json)
            .with_context(|| format!("failed to write manifest: {}", manifest_path.display()))?;

        // Update global index.
        self.update_index_entry(name, SessionStatus::Running)?;

        tracing::info!("session '{}' created (socket: {})", name, socket_path);
        Ok(manifest)
    }

    /// Read a session manifest.
    pub fn read(&self, name: &str) -> anyhow::Result<SessionManifest> {
        let path = self.manifest_path(name);
        let json = std::fs::read_to_string(&path)
            .with_context(|| format!("session '{}' not found at {}", name, path.display()))?;
        serde_json::from_str(&json)
            .with_context(|| format!("invalid manifest for session '{}'", name))
    }

    /// Update the pane count and write back to the manifest.
    pub fn update_pane_count(&self, name: &str, count: usize) -> anyhow::Result<()> {
        let mut manifest = self.read(name)?;
        manifest.pane_count = count;
        let json = serde_json::to_string_pretty(&manifest)?;
        std::fs::write(self.manifest_path(name), &json)?;
        Ok(())
    }

    /// Mark a session as stopped.
    pub fn mark_stopped(&self, name: &str) -> anyhow::Result<()> {
        let mut manifest = self.read(name)?;
        manifest.status = SessionStatus::Stopped;
        let json = serde_json::to_string_pretty(&manifest)?;
        std::fs::write(self.manifest_path(name), &json)?;
        self.update_index_entry(name, SessionStatus::Stopped)?;
        Ok(())
    }

    /// List all known sessions from the global index.
    pub fn list(&self) -> anyhow::Result<Vec<SessionIndexEntry>> {
        let index_path = self.sessions_dir.join("sessions.json");
        if !index_path.exists() {
            return Ok(Vec::new());
        }
        let json = std::fs::read_to_string(&index_path)?;
        serde_json::from_str(&json).context("invalid sessions.json")
    }

    /// Kill a session: mark stopped in manifest + index.
    pub fn kill(&self, name: &str) -> anyhow::Result<()> {
        self.mark_stopped(name)?;
        // Remove the socket file if it exists (named pipe on Windows).
        let socket = self.socket_path(name);
        if let Err(e) = std::fs::remove_file(&socket) {
            tracing::debug!("could not remove socket {}: {}", socket, e);
        }
        tracing::info!("session '{}' killed", name);
        Ok(())
    }

    /// Get the socket path for a session.
    /// Looks up the manifest first; falls back to the deterministic path.
    pub fn socket_path_for(&self, name: &str) -> anyhow::Result<String> {
        match self.read(name) {
            Ok(manifest) => Ok(manifest.socket_path),
            Err(_) => Ok(self.socket_path(name)),
        }
    }

    /// Determine the last-used session from the index (most recently created).
    pub fn last_session(&self) -> anyhow::Result<Option<SessionIndexEntry>> {
        let mut sessions = self.list()?;
        sessions.sort_by_key(|b| std::cmp::Reverse(b.created_at));
        Ok(sessions.into_iter().next())
    }

    // ---- private helpers ---------------------------------------------------

    fn session_dir(&self, name: &str) -> PathBuf {
        self.sessions_dir.join(name)
    }

    fn manifest_path(&self, name: &str) -> PathBuf {
        self.session_dir(name).join("manifest.json")
    }

    /// Deterministic local socket path.
    fn socket_path(&self, name: &str) -> String {
        #[cfg(windows)]
        {
            format!("\\\\.\\pipe\\meper-{}", name)
        }
        #[cfg(not(windows))]
        {
            format!("/tmp/meper-{}", name)
        }
    }

    fn validate_name(&self, name: &str) -> anyhow::Result<()> {
        if name.is_empty() {
            anyhow::bail!("session name must not be empty");
        }
        if name.len() > 64 {
            anyhow::bail!("session name must be at most 64 characters");
        }
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            anyhow::bail!(
                "session name '{}' contains invalid characters (allowed: [a-zA-Z0-9_-])",
                name
            );
        }
        Ok(())
    }

    fn update_index_entry(&self, name: &str, status: SessionStatus) -> anyhow::Result<()> {
        let index_path = self.sessions_dir.join("sessions.json");
        let mut entries: Vec<SessionIndexEntry> = if index_path.exists() {
            let json = std::fs::read_to_string(&index_path)?;
            serde_json::from_str(&json).unwrap_or_default()
        } else {
            Vec::new()
        };

        // Remove existing entry for this name (if any) and replace.
        entries.retain(|e| e.name != name);
        entries.push(SessionIndexEntry {
            name: name.to_string(),
            created_at: Utc::now(),
            status,
        });

        let json = serde_json::to_string_pretty(&entries)?;
        std::fs::write(&index_path, &json)?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_registry() -> (tempfile::TempDir, SessionRegistry) {
        let dir = tempfile::tempdir().expect("failed to create temp dir");
        let registry = SessionRegistry::new(dir.path());
        registry.ensure_dirs().expect("failed to ensure dirs");
        (dir, registry)
    }

    #[test]
    fn create_and_read_session() {
        let (_tmp, registry) = temp_registry();
        registry.create("dev").expect("failed to create session");
        let manifest = registry.read("dev").expect("failed to read session");
        assert_eq!(manifest.name, "dev");
        assert_eq!(manifest.status, SessionStatus::Running);
        assert_eq!(manifest.pane_count, 0);
        assert!(manifest.socket_path.contains("meper-dev"));
    }

    #[test]
    fn list_sessions() {
        let (_tmp, registry) = temp_registry();
        registry.create("dev").unwrap();
        registry.create("test").unwrap();
        let list = registry.list().unwrap();
        assert_eq!(list.len(), 2);
        let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"dev"));
        assert!(names.contains(&"test"));
    }

    #[test]
    fn kill_session() {
        let (_tmp, registry) = temp_registry();
        registry.create("dev").unwrap();
        registry.kill("dev").unwrap();
        let manifest = registry.read("dev").unwrap();
        assert_eq!(manifest.status, SessionStatus::Stopped);
    }

    #[test]
    fn socket_path_determinism() {
        let (_tmp, registry) = temp_registry();
        let path1 = registry.socket_path("dev");
        let path2 = registry.socket_path("dev");
        assert_eq!(path1, path2);
        let path3 = registry.socket_path("test");
        assert_ne!(path1, path3);
    }

    #[test]
    fn validate_name_rejects_empty() {
        let (_tmp, registry) = temp_registry();
        assert!(registry.create("").is_err());
    }

    #[test]
    fn validate_name_rejects_too_long() {
        let (_tmp, registry) = temp_registry();
        let long_name = "a".repeat(65);
        assert!(registry.create(&long_name).is_err());
    }

    #[test]
    fn validate_name_rejects_special_chars() {
        let (_tmp, registry) = temp_registry();
        assert!(registry.create("bad name").is_err());
        assert!(registry.create("bad/name").is_err());
    }

    #[test]
    fn last_session_returns_most_recent() {
        let (_tmp, registry) = temp_registry();
        registry.create("first").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        registry.create("second").unwrap();
        let last = registry.last_session().unwrap().expect("should find a session");
        assert_eq!(last.name, "second");
    }
}
