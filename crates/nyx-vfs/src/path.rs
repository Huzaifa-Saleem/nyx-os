//! Absolute-path normalization for the VFS (pure, no I/O).

use crate::VfsError;

/// Normalize an absolute path, resolving `.` and `..` segments and collapsing
/// redundant separators. The result has no trailing slash (except root `/`).
///
/// Paths must be absolute; a relative path is an [`VfsError::InvalidPath`].
pub fn normalize(path: &str) -> Result<String, VfsError> {
    if !path.starts_with('/') {
        return Err(VfsError::InvalidPath(path.to_string()));
    }
    let mut stack: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop(); // popping past root stays at root
            }
            s => stack.push(s),
        }
    }
    if stack.is_empty() {
        Ok("/".to_string())
    } else {
        Ok(format!("/{}", stack.join("/")))
    }
}

/// The parent directory of a normalized path. The parent of `/` is `/`.
pub fn parent_of(path: &str) -> &str {
    if path == "/" {
        return "/";
    }
    match path.rfind('/') {
        Some(0) => "/",
        Some(i) => &path[..i],
        None => "/",
    }
}

/// The final component of a normalized path (`""` for root).
pub fn base_name(path: &str) -> &str {
    if path == "/" {
        return "";
    }
    match path.rfind('/') {
        Some(i) => &path[i + 1..],
        None => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_dot_and_dotdot() {
        assert_eq!(normalize("/a/b/../c").unwrap(), "/a/c");
        assert_eq!(normalize("/a/./b/").unwrap(), "/a/b");
        assert_eq!(normalize("//a///b").unwrap(), "/a/b");
        assert_eq!(normalize("/..").unwrap(), "/");
        assert_eq!(normalize("/").unwrap(), "/");
    }

    #[test]
    fn rejects_relative() {
        assert!(matches!(normalize("a/b"), Err(VfsError::InvalidPath(_))));
    }

    #[test]
    fn parent_and_base() {
        assert_eq!(parent_of("/a/b/c"), "/a/b");
        assert_eq!(parent_of("/a"), "/");
        assert_eq!(parent_of("/"), "/");
        assert_eq!(base_name("/a/b"), "b");
        assert_eq!(base_name("/"), "");
    }
}
