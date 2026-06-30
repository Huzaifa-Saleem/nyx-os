//! A deterministic users and groups account model for Nyx OS.
//!
//! This crate provides a small, pure (no wall-clock, no randomness) in-memory
//! account database. It models [`User`]s and [`Group`]s and exposes an
//! [`Accounts`] database that rejects duplicate identifiers and offers
//! deterministic lookups by id or name.
//!
//! Every operation that can fail returns a [`Result`] or [`Option`]; the crate
//! never panics on runtime input.
//!
//! # Example
//!
//! ```
//! use nyx_account::{Accounts, User, Group};
//!
//! let mut db = Accounts::new();
//!
//! // A group the user will primarily belong to.
//! db.add_group(Group::new(1000, "staff")).unwrap();
//! db.add_group(Group::new(27, "sudo")).unwrap();
//!
//! // A user whose primary group is `staff` and who is a supplementary
//! // member of `sudo`.
//! let user = User::new(1000, "ada", "/home/ada", "/bin/sh")
//!     .with_primary_group(1000)
//!     .with_group(27);
//! db.add_user(user).unwrap();
//!
//! // Duplicate uids are rejected.
//! assert!(db.add_user(User::new(1000, "other", "/home/other", "/bin/sh")).is_err());
//!
//! // `groups_of` merges the primary group and supplementary memberships,
//! // ordered deterministically by gid.
//! let names: Vec<&str> = db.groups_of(1000).iter().map(|g| g.name.as_str()).collect();
//! assert_eq!(names, vec!["sudo", "staff"]);
//!
//! assert!(db.is_member(1000, 27));
//! assert_eq!(db.user_by_name("ada").map(|u| u.uid), Some(1000));
//! ```

#![forbid(unsafe_code)]

/// Errors returned when mutating the [`Accounts`] database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountError {
    /// A user with the given uid already exists.
    DuplicateUid(u32),
    /// A group with the given gid already exists.
    DuplicateGid(u32),
    /// A user with the given name already exists.
    DuplicateUserName(String),
    /// A group with the given name already exists.
    DuplicateGroupName(String),
}

impl std::fmt::Display for AccountError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AccountError::DuplicateUid(uid) => write!(f, "duplicate uid: {uid}"),
            AccountError::DuplicateGid(gid) => write!(f, "duplicate gid: {gid}"),
            AccountError::DuplicateUserName(name) => write!(f, "duplicate user name: {name}"),
            AccountError::DuplicateGroupName(name) => write!(f, "duplicate group name: {name}"),
        }
    }
}

impl std::error::Error for AccountError {}

/// A system user account.
///
/// `primary` is the optional primary group id; `groups` holds supplementary
/// group ids the user belongs to. Use the builder-style `with_*` helpers to
/// construct a fully populated user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    /// Unique numeric user id.
    pub uid: u32,
    /// Unique login name.
    pub name: String,
    /// Home directory path.
    pub home: String,
    /// Login shell path.
    pub shell: String,
    /// Optional primary group id.
    pub primary: Option<u32>,
    /// Supplementary group ids the user belongs to.
    pub groups: Vec<u32>,
}

impl User {
    /// Creates a new user with no primary group and no supplementary groups.
    pub fn new(
        uid: u32,
        name: impl Into<String>,
        home: impl Into<String>,
        shell: impl Into<String>,
    ) -> Self {
        User {
            uid,
            name: name.into(),
            home: home.into(),
            shell: shell.into(),
            primary: None,
            groups: Vec::new(),
        }
    }

    /// Sets the primary group id, consuming and returning `self`.
    pub fn with_primary_group(mut self, gid: u32) -> Self {
        self.primary = Some(gid);
        self
    }

    /// Adds a supplementary group id, consuming and returning `self`.
    ///
    /// Duplicate ids are ignored so the supplementary list stays unique.
    pub fn with_group(mut self, gid: u32) -> Self {
        if !self.groups.contains(&gid) {
            self.groups.push(gid);
        }
        self
    }
}

/// A system group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Unique numeric group id.
    pub gid: u32,
    /// Unique group name.
    pub name: String,
    /// Member user ids declared directly on the group.
    pub members: Vec<u32>,
}

impl Group {
    /// Creates a new group with no declared members.
    pub fn new(gid: u32, name: impl Into<String>) -> Self {
        Group {
            gid,
            name: name.into(),
            members: Vec::new(),
        }
    }

    /// Adds a member uid, consuming and returning `self`.
    ///
    /// Duplicate ids are ignored so the member list stays unique.
    pub fn with_member(mut self, uid: u32) -> Self {
        if !self.members.contains(&uid) {
            self.members.push(uid);
        }
        self
    }
}

/// An in-memory database of [`User`]s and [`Group`]s.
///
/// All lookups are deterministic. Insertion order is preserved internally, and
/// aggregate queries such as [`Accounts::groups_of`] return results ordered by
/// gid so output does not depend on insertion order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Accounts {
    users: Vec<User>,
    groups: Vec<Group>,
}

impl Accounts {
    /// Creates an empty database.
    pub fn new() -> Self {
        Accounts {
            users: Vec::new(),
            groups: Vec::new(),
        }
    }

    /// Adds a user, rejecting a duplicate uid or name.
    ///
    /// # Errors
    ///
    /// Returns [`AccountError::DuplicateUid`] or
    /// [`AccountError::DuplicateUserName`] if a matching user already exists.
    pub fn add_user(&mut self, user: User) -> Result<(), AccountError> {
        if self.users.iter().any(|u| u.uid == user.uid) {
            return Err(AccountError::DuplicateUid(user.uid));
        }
        if self.users.iter().any(|u| u.name == user.name) {
            return Err(AccountError::DuplicateUserName(user.name));
        }
        self.users.push(user);
        Ok(())
    }

    /// Adds a group, rejecting a duplicate gid or name.
    ///
    /// # Errors
    ///
    /// Returns [`AccountError::DuplicateGid`] or
    /// [`AccountError::DuplicateGroupName`] if a matching group already exists.
    pub fn add_group(&mut self, group: Group) -> Result<(), AccountError> {
        if self.groups.iter().any(|g| g.gid == group.gid) {
            return Err(AccountError::DuplicateGid(group.gid));
        }
        if self.groups.iter().any(|g| g.name == group.name) {
            return Err(AccountError::DuplicateGroupName(group.name));
        }
        self.groups.push(group);
        Ok(())
    }

    /// Returns the user with the given uid, if any.
    pub fn user_by_uid(&self, uid: u32) -> Option<&User> {
        self.users.iter().find(|u| u.uid == uid)
    }

    /// Returns the user with the given name, if any.
    pub fn user_by_name(&self, name: &str) -> Option<&User> {
        self.users.iter().find(|u| u.name == name)
    }

    /// Returns the group with the given gid, if any.
    pub fn group_by_gid(&self, gid: u32) -> Option<&Group> {
        self.groups.iter().find(|g| g.gid == gid)
    }

    /// Returns the group with the given name, if any.
    pub fn group_by_name(&self, name: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.name == name)
    }

    /// Returns every group the user belongs to, ordered by gid.
    ///
    /// A group is included when it is the user's primary group, when the user
    /// lists it as a supplementary group, or when the group declares the user
    /// in its members list. Each group is returned at most once. An unknown
    /// uid, or a referenced gid with no matching group, yields no entry.
    pub fn groups_of(&self, uid: u32) -> Vec<&Group> {
        let mut gids: Vec<u32> = Vec::new();
        let push = |gid: u32, acc: &mut Vec<u32>| {
            if !acc.contains(&gid) {
                acc.push(gid);
            }
        };

        if let Some(user) = self.user_by_uid(uid) {
            if let Some(primary) = user.primary {
                push(primary, &mut gids);
            }
            for &gid in &user.groups {
                push(gid, &mut gids);
            }
        }

        for group in &self.groups {
            if group.members.contains(&uid) {
                push(group.gid, &mut gids);
            }
        }

        let mut result: Vec<&Group> = gids
            .into_iter()
            .filter_map(|gid| self.group_by_gid(gid))
            .collect();
        result.sort_by_key(|g| g.gid);
        result
    }

    /// Reports whether the user belongs to the group with the given gid.
    ///
    /// Membership covers the primary group, supplementary groups, and the
    /// group's declared members list.
    pub fn is_member(&self, uid: u32, gid: u32) -> bool {
        self.groups_of(uid).iter().any(|g| g.gid == gid)
    }

    /// Returns all users in insertion order.
    pub fn users(&self) -> &[User] {
        &self.users
    }

    /// Returns all groups in insertion order.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_db() -> Accounts {
        let mut db = Accounts::new();
        db.add_group(Group::new(1000, "staff")).unwrap();
        db.add_group(Group::new(27, "sudo")).unwrap();
        db.add_group(Group::new(4, "adm").with_member(1000)).unwrap();
        db.add_user(
            User::new(1000, "ada", "/home/ada", "/bin/sh")
                .with_primary_group(1000)
                .with_group(27),
        )
        .unwrap();
        db
    }

    #[test]
    fn add_and_lookup_user() {
        let db = sample_db();
        assert_eq!(db.user_by_uid(1000).unwrap().name, "ada");
        assert_eq!(db.user_by_name("ada").unwrap().uid, 1000);
        assert!(db.user_by_uid(42).is_none());
        assert!(db.user_by_name("nobody").is_none());
    }

    #[test]
    fn add_and_lookup_group() {
        let db = sample_db();
        assert_eq!(db.group_by_gid(27).unwrap().name, "sudo");
        assert_eq!(db.group_by_name("staff").unwrap().gid, 1000);
        assert!(db.group_by_gid(9999).is_none());
        assert!(db.group_by_name("wheel").is_none());
    }

    #[test]
    fn rejects_duplicate_uid() {
        let mut db = sample_db();
        let err = db
            .add_user(User::new(1000, "clone", "/home/clone", "/bin/sh"))
            .unwrap_err();
        assert_eq!(err, AccountError::DuplicateUid(1000));
    }

    #[test]
    fn rejects_duplicate_user_name() {
        let mut db = sample_db();
        let err = db
            .add_user(User::new(2000, "ada", "/home/ada2", "/bin/sh"))
            .unwrap_err();
        assert_eq!(err, AccountError::DuplicateUserName("ada".to_string()));
    }

    #[test]
    fn rejects_duplicate_gid_and_group_name() {
        let mut db = sample_db();
        assert_eq!(
            db.add_group(Group::new(27, "other")).unwrap_err(),
            AccountError::DuplicateGid(27)
        );
        assert_eq!(
            db.add_group(Group::new(55, "sudo")).unwrap_err(),
            AccountError::DuplicateGroupName("sudo".to_string())
        );
    }

    #[test]
    fn groups_of_merges_sources_and_orders_by_gid() {
        let db = sample_db();
        // primary = 1000 (staff), supplementary = 27 (sudo),
        // declared member of 4 (adm). Sorted by gid: 4, 27, 1000.
        let gids: Vec<u32> = db.groups_of(1000).iter().map(|g| g.gid).collect();
        assert_eq!(gids, vec![4, 27, 1000]);
    }

    #[test]
    fn groups_of_unknown_user_is_empty() {
        let db = sample_db();
        assert!(db.groups_of(54321).is_empty());
    }

    #[test]
    fn groups_of_deduplicates() {
        let mut db = Accounts::new();
        db.add_group(Group::new(5, "dup").with_member(1)).unwrap();
        // Same gid 5 referenced as primary, supplementary, and via members.
        db.add_user(
            User::new(1, "u", "/home/u", "/bin/sh")
                .with_primary_group(5)
                .with_group(5),
        )
        .unwrap();
        let groups = db.groups_of(1);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].gid, 5);
    }

    #[test]
    fn is_member_checks_all_membership_kinds() {
        let db = sample_db();
        assert!(db.is_member(1000, 1000)); // primary
        assert!(db.is_member(1000, 27)); // supplementary
        assert!(db.is_member(1000, 4)); // declared member
        assert!(!db.is_member(1000, 999)); // unrelated
        assert!(!db.is_member(0, 1000)); // unknown user
    }

    #[test]
    fn dangling_gid_reference_is_skipped() {
        let mut db = Accounts::new();
        // User references gid 77 that has no group.
        db.add_user(
            User::new(1, "u", "/home/u", "/bin/sh").with_primary_group(77),
        )
        .unwrap();
        assert!(db.groups_of(1).is_empty());
        assert!(!db.is_member(1, 77));
    }

    #[test]
    fn builders_ignore_duplicate_ids() {
        let user = User::new(1, "u", "/home/u", "/bin/sh")
            .with_group(7)
            .with_group(7);
        assert_eq!(user.groups, vec![7]);
        let group = Group::new(1, "g").with_member(3).with_member(3);
        assert_eq!(group.members, vec![3]);
    }

    #[test]
    fn insertion_order_preserved_in_accessors() {
        let db = sample_db();
        let gids: Vec<u32> = db.groups().iter().map(|g| g.gid).collect();
        assert_eq!(gids, vec![1000, 27, 4]);
        assert_eq!(db.users().len(), 1);
    }
}
