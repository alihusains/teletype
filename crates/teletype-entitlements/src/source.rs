//! Where a grant comes from, and where it is kept.
//!
//! Two implementations: [`MockSource`] for tests and for the app's offline dev
//! build, and the real service client that lives in the desktop crate. Keeping
//! the trait here means the whole tier table is testable with no network and no
//! RevenueCat account.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::grant::Grant;

/// Anything that can hand back the last known grant.
pub trait GrantSource {
    /// The error type a real client returns. One message, no secret.
    type Error;

    /// The cached or freshly fetched grant. `None` means "no account".
    fn current(&self) -> Result<Option<Grant>, Self::Error>;
}

/// A fixed answer, for tests and for the dev build.
#[derive(Debug, Clone, Default)]
pub struct MockSource {
    grant: Option<Grant>,
}

impl MockSource {
    /// Always Free. The dev default, so a developer never has Pro by accident.
    pub fn free() -> Self {
        Self { grant: None }
    }

    /// Always this grant.
    pub fn with(grant: Grant) -> Self {
        Self { grant: Some(grant) }
    }
}

impl GrantSource for MockSource {
    type Error = std::convert::Infallible;

    fn current(&self) -> Result<Option<Grant>, Self::Error> {
        Ok(self.grant.clone())
    }
}

/// Why a cached grant could not be read.
#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    /// The file could not be read or written.
    #[error("entitlement cache io: {0}")]
    Io(#[from] io::Error),
    /// The file is not a grant. Treated as "no grant"; never a crash.
    #[error("entitlement cache is corrupt: {0}")]
    Corrupt(#[from] serde_json::Error),
}

/// The on-disk grant. Written atomically, quarantined when corrupt, same rules
/// as `settings.json`.
#[derive(Debug, Clone)]
pub struct GrantCache {
    path: PathBuf,
}

impl GrantCache {
    /// Cache at `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The cache file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Read the grant. A missing file is `Ok(None)`. A corrupt file is moved
    /// aside as `<name>.corrupt` and reported as `Ok(None)`, so one bad write
    /// cannot stop the app starting.
    pub fn load(&self) -> Result<Option<Grant>, CacheError> {
        let raw = match fs::read_to_string(&self.path) {
            Ok(raw) => raw,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(CacheError::Io(err)),
        };

        match serde_json::from_str::<Grant>(&raw) {
            Ok(grant) => Ok(Some(grant)),
            Err(err) => {
                let quarantine = self.path.with_extension("corrupt");
                // Best effort: if the move fails, the next write overwrites it.
                let _ = fs::rename(&self.path, quarantine);
                Err(CacheError::Corrupt(err))
            }
        }
    }

    /// Write the grant: temp file in the same directory, then rename, so a
    /// crash mid-write leaves the old grant in place.
    pub fn save(&self, grant: &Grant) -> Result<(), CacheError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = self.path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(grant)?)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    /// Delete the cached grant, for sign-out.
    pub fn clear(&self) -> Result<(), CacheError> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(CacheError::Io(err)),
        }
    }
}
