//! # nyx-vfs
//!
//! A virtual filesystem where **every operation is gated by a capability**.
//! Apps don't see a global tree — they see only the paths a `nyx-core` Files
//! capability grants them. Hand an app read/write on `/home/aria` and it can
//! touch exactly that subtree and nothing else.
//!
//! ```
//! use nyx_vfs::Vfs;
//! use nyx_core::{Capability, Scope, Access};
//!
//! let mut fs = Vfs::new();
//! let admin = [Vfs::root_capability()]; // full access, for setup
//! fs.mkdir(&admin, "/home").unwrap();
//! fs.mkdir(&admin, "/home/aria").unwrap();
//! fs.write(&admin, "/home/aria/notes.txt", b"hello".to_vec()).unwrap();
//!
//! // An app granted only /home/aria can read there…
//! let app = [Capability::named(Scope::Files, Access::Read, "/home/aria")];
//! assert_eq!(fs.read(&app, "/home/aria/notes.txt").unwrap(), b"hello");
//! // …but is denied everywhere else.
//! assert!(fs.read(&app, "/home/other/secret").is_err());
//! ```

mod path;
mod vfs;

pub use path::{base_name, normalize, parent_of};
pub use vfs::{Metadata, Vfs};

/// Errors from VFS operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VfsError {
    InvalidPath(String),
    NotFound(String),
    NotADirectory(String),
    IsADirectory(String),
    AlreadyExists(String),
    /// The caller's capabilities do not cover this path.
    Denied(String),
    NotUtf8(String),
}

impl std::fmt::Display for VfsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VfsError::InvalidPath(p) => write!(f, "invalid path: {p}"),
            VfsError::NotFound(p) => write!(f, "no such path: {p}"),
            VfsError::NotADirectory(p) => write!(f, "not a directory: {p}"),
            VfsError::IsADirectory(p) => write!(f, "is a directory: {p}"),
            VfsError::AlreadyExists(p) => write!(f, "already exists: {p}"),
            VfsError::Denied(p) => write!(f, "permission denied: {p}"),
            VfsError::NotUtf8(p) => write!(f, "not valid UTF-8: {p}"),
        }
    }
}

impl std::error::Error for VfsError {}

#[cfg(test)]
mod tests {
    use super::*;
    use nyx_core::{Access, Capability, Scope};

    fn admin() -> Vec<Capability> {
        vec![Vfs::root_capability()]
    }

    fn populated() -> Vfs {
        let mut fs = Vfs::new();
        let a = admin();
        fs.mkdir(&a, "/home").unwrap();
        fs.mkdir(&a, "/home/aria").unwrap();
        fs.mkdir(&a, "/home/other").unwrap();
        fs.write(&a, "/home/aria/notes.txt", b"hello".to_vec()).unwrap();
        fs.write(&a, "/home/other/secret", b"shh".to_vec()).unwrap();
        fs
    }

    #[test]
    fn write_read_round_trip() {
        let fs = populated();
        assert_eq!(fs.read_to_string(&admin(), "/home/aria/notes.txt").unwrap(), "hello");
    }

    #[test]
    fn scoped_capability_allows_within_and_denies_outside() {
        let fs = populated();
        let app = vec![Capability::named(Scope::Files, Access::Read, "/home/aria")];
        assert!(fs.read(&app, "/home/aria/notes.txt").is_ok());
        // Outside the grant → denied (regardless of existence).
        assert_eq!(
            fs.read(&app, "/home/other/secret"),
            Err(VfsError::Denied("/home/other/secret".into()))
        );
    }

    #[test]
    fn prefix_boundary_is_respected() {
        let fs = populated();
        // A grant on /home/aria must NOT cover a sibling like /home/ariax.
        let app = vec![Capability::named(Scope::Files, Access::Read, "/home/aria")];
        assert!(fs.read(&app, "/home/ariax/file").is_err());
    }

    #[test]
    fn read_only_capability_cannot_write() {
        let mut fs = populated();
        let ro = vec![Capability::named(Scope::Files, Access::Read, "/home/aria")];
        assert!(matches!(
            fs.write(&ro, "/home/aria/new.txt", b"x".to_vec()),
            Err(VfsError::Denied(_))
        ));
    }

    #[test]
    fn list_returns_children() {
        let fs = populated();
        assert_eq!(fs.list(&admin(), "/home").unwrap(), vec!["aria", "other"]);
        assert_eq!(fs.list(&admin(), "/home/aria").unwrap(), vec!["notes.txt"]);
    }

    #[test]
    fn stat_reports_kind_and_size() {
        let fs = populated();
        assert_eq!(fs.stat(&admin(), "/home/aria").unwrap(), Metadata { is_dir: true, size: 0 });
        assert_eq!(fs.stat(&admin(), "/home/aria/notes.txt").unwrap(), Metadata { is_dir: false, size: 5 });
    }

    #[test]
    fn remove_is_recursive() {
        let mut fs = populated();
        fs.remove(&admin(), "/home/aria").unwrap();
        assert!(fs.read(&admin(), "/home/aria/notes.txt").is_err());
        assert_eq!(fs.list(&admin(), "/home").unwrap(), vec!["other"]);
    }

    #[test]
    fn errors_for_missing_and_kind_mismatch() {
        let fs = populated();
        assert!(matches!(fs.read(&admin(), "/nope"), Err(VfsError::NotFound(_))));
        assert!(matches!(fs.read(&admin(), "/home"), Err(VfsError::IsADirectory(_))));
        assert!(matches!(fs.list(&admin(), "/home/aria/notes.txt"), Err(VfsError::NotADirectory(_))));
    }

    #[test]
    fn readwrite_grant_satisfies_both() {
        let mut fs = populated();
        let rw = vec![Capability::named(Scope::Files, Access::ReadWrite, "/home/aria")];
        fs.write(&rw, "/home/aria/new.txt", b"y".to_vec()).unwrap();
        assert_eq!(fs.read(&rw, "/home/aria/new.txt").unwrap(), b"y");
    }
}
