//! An in-memory virtual filesystem whose every operation is gated by a
//! `nyx-core` Files capability. An app is handed a set of capabilities (e.g.
//! read/write on `/home/aria`) and the VFS only lets it touch paths those
//! capabilities cover — the sandbox in action.

use std::collections::BTreeMap;

use nyx_core::{Access, Capability, Scope, Selector};

use crate::path::{base_name, normalize, parent_of};
use crate::VfsError;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    Dir,
    File(Vec<u8>),
}

/// Metadata about a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub is_dir: bool,
    pub size: usize,
}

/// A capability-scoped virtual filesystem.
#[derive(Clone, Debug)]
pub struct Vfs {
    entries: BTreeMap<String, Entry>,
}

impl Default for Vfs {
    fn default() -> Self {
        Vfs::new()
    }
}

impl Vfs {
    pub fn new() -> Self {
        let mut entries = BTreeMap::new();
        entries.insert("/".to_string(), Entry::Dir);
        Vfs { entries }
    }

    /// A full-access capability (the system/installer holds this).
    pub fn root_capability() -> Capability {
        Capability::new(Scope::Files, Access::ReadWrite)
    }

    fn authorized(caps: &[Capability], path: &str, access: Access) -> bool {
        caps.iter().any(|c| {
            c.scope == Scope::Files && c.access.satisfies(access) && selector_covers(&c.selector, path)
        })
    }

    /// Create a directory. Requires a `Write` capability covering `path`.
    pub fn mkdir(&mut self, caps: &[Capability], path: &str) -> Result<(), VfsError> {
        let p = normalize(path)?;
        if !Self::authorized(caps, &p, Access::Write) {
            return Err(VfsError::Denied(p));
        }
        if self.entries.contains_key(&p) {
            return Err(VfsError::AlreadyExists(p));
        }
        self.require_dir(parent_of(&p))?;
        self.entries.insert(p, Entry::Dir);
        Ok(())
    }

    /// Write (creating or overwriting) a file. Requires `Write` on `path`.
    pub fn write(
        &mut self,
        caps: &[Capability],
        path: &str,
        bytes: impl Into<Vec<u8>>,
    ) -> Result<(), VfsError> {
        let p = normalize(path)?;
        if !Self::authorized(caps, &p, Access::Write) {
            return Err(VfsError::Denied(p));
        }
        self.require_dir(parent_of(&p))?;
        if matches!(self.entries.get(&p), Some(Entry::Dir)) {
            return Err(VfsError::IsADirectory(p));
        }
        self.entries.insert(p, Entry::File(bytes.into()));
        Ok(())
    }

    /// Read a file's bytes. Requires `Read` on `path`.
    pub fn read(&self, caps: &[Capability], path: &str) -> Result<Vec<u8>, VfsError> {
        let p = normalize(path)?;
        if !Self::authorized(caps, &p, Access::Read) {
            return Err(VfsError::Denied(p));
        }
        match self.entries.get(&p) {
            Some(Entry::File(b)) => Ok(b.clone()),
            Some(Entry::Dir) => Err(VfsError::IsADirectory(p)),
            None => Err(VfsError::NotFound(p)),
        }
    }

    /// Read a file as UTF-8 text.
    pub fn read_to_string(&self, caps: &[Capability], path: &str) -> Result<String, VfsError> {
        let bytes = self.read(caps, path)?;
        String::from_utf8(bytes).map_err(|_| VfsError::NotUtf8(normalize(path).unwrap_or_default()))
    }

    /// List a directory's immediate child names. Requires `Read` on `path`.
    pub fn list(&self, caps: &[Capability], path: &str) -> Result<Vec<String>, VfsError> {
        let p = normalize(path)?;
        if !Self::authorized(caps, &p, Access::Read) {
            return Err(VfsError::Denied(p));
        }
        self.require_dir(&p)?;
        let mut out: Vec<String> = self
            .entries
            .keys()
            .filter(|k| k.as_str() != p && parent_of(k) == p)
            .map(|k| base_name(k).to_string())
            .collect();
        out.sort();
        Ok(out)
    }

    /// Stat a path. Requires `Read` on `path`.
    pub fn stat(&self, caps: &[Capability], path: &str) -> Result<Metadata, VfsError> {
        let p = normalize(path)?;
        if !Self::authorized(caps, &p, Access::Read) {
            return Err(VfsError::Denied(p));
        }
        match self.entries.get(&p) {
            Some(Entry::Dir) => Ok(Metadata { is_dir: true, size: 0 }),
            Some(Entry::File(b)) => Ok(Metadata { is_dir: false, size: b.len() }),
            None => Err(VfsError::NotFound(p)),
        }
    }

    /// Remove a path (recursively for directories). Requires `Write` on `path`.
    pub fn remove(&mut self, caps: &[Capability], path: &str) -> Result<(), VfsError> {
        let p = normalize(path)?;
        if p == "/" {
            return Err(VfsError::Denied(p));
        }
        if !Self::authorized(caps, &p, Access::Write) {
            return Err(VfsError::Denied(p));
        }
        if !self.entries.contains_key(&p) {
            return Err(VfsError::NotFound(p));
        }
        let prefix = format!("{p}/");
        let doomed: Vec<String> = self
            .entries
            .keys()
            .filter(|k| **k == p || k.starts_with(&prefix))
            .cloned()
            .collect();
        for k in doomed {
            self.entries.remove(&k);
        }
        Ok(())
    }

    fn require_dir(&self, path: &str) -> Result<(), VfsError> {
        match self.entries.get(path) {
            Some(Entry::Dir) => Ok(()),
            Some(_) => Err(VfsError::NotADirectory(path.to_string())),
            None => Err(VfsError::NotFound(path.to_string())),
        }
    }
}

/// Whether a Files capability's selector covers a path, using path-prefix
/// semantics (a grant on `/home/aria` covers `/home/aria` and everything
/// beneath it, but not `/home/ariax`).
fn selector_covers(sel: &Selector, path: &str) -> bool {
    match sel {
        Selector::All => true,
        Selector::Named(prefix) => {
            let pre = normalize(prefix).unwrap_or_else(|_| prefix.clone());
            pre == "/" || path == pre || path.starts_with(&format!("{pre}/"))
        }
    }
}
