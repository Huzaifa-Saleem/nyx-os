//! Unix file permission bits for Nyx OS.
//!
//! This crate models the lower 12 bits of a Unix file mode: read/write/execute
//! for owner, group, and other, plus the setuid, setgid, and sticky special
//! bits. It is pure `std`, deterministic, and never panics on bad input —
//! parsing functions return a [`Result`] with a descriptive [`PermError`].
//!
//! # Layout of the 12 bits
//!
//! ```text
//!  bit:  11    10     9      8 7 6     5 4 3     2 1 0
//!       setuid setgid sticky  r w x     r w x     r w x
//!                              owner     group     other
//! ```
//!
//! # Example
//!
//! ```
//! use nyx_permbits::Mode;
//!
//! // Parse the classic "rwxr-xr-x" directory/binary permission.
//! let m = Mode::from_octal("0755").unwrap();
//! assert_eq!(m.to_symbolic(), "rwxr-xr-x");
//! assert_eq!(m.to_octal(), "0755");
//!
//! assert!(m.owner().write);
//! assert!(!m.group().write);
//! assert!(!m.setuid());
//!
//! // Symbolic parsing round-trips back to the same mode.
//! let m2 = Mode::parse_symbolic("rwxr-xr-x").unwrap();
//! assert_eq!(m, m2);
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// Mask covering the lower 12 meaningful permission bits.
const PERM_MASK: u16 = 0o7777;

/// The setuid bit (`0o4000`).
const SETUID: u16 = 0o4000;
/// The setgid bit (`0o2000`).
const SETGID: u16 = 0o2000;
/// The sticky bit (`0o1000`).
const STICKY: u16 = 0o1000;

/// An error produced while parsing a permission mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermError {
    /// The input was empty.
    Empty,
    /// An octal string contained a character that is not `0`..=`7`.
    InvalidOctalDigit(char),
    /// An octal string described bits outside the lower 12 (greater than `0o7777`).
    OctalOutOfRange,
    /// An octal string had too many digits (more than 4, or 3 without a leading special digit).
    OctalTooLong,
    /// A symbolic string did not have exactly 9 or 10 characters.
    SymbolicWrongLength(usize),
    /// A symbolic string contained an invalid character at the given position.
    InvalidSymbolicChar {
        /// Zero-based index into the symbolic string.
        position: usize,
        /// The offending character.
        found: char,
    },
}

impl fmt::Display for PermError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PermError::Empty => write!(f, "permission string is empty"),
            PermError::InvalidOctalDigit(c) => {
                write!(f, "invalid octal digit '{c}' (expected 0-7)")
            }
            PermError::OctalOutOfRange => {
                write!(f, "octal value exceeds 0o7777 (12 permission bits)")
            }
            PermError::OctalTooLong => write!(f, "octal string has too many digits"),
            PermError::SymbolicWrongLength(n) => {
                write!(f, "symbolic string must be 9 or 10 chars, got {n}")
            }
            PermError::InvalidSymbolicChar { position, found } => {
                write!(f, "invalid symbolic char '{found}' at position {position}")
            }
        }
    }
}

impl std::error::Error for PermError {}

/// A read/write/execute triple for a single permission class
/// (owner, group, or other).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Perm {
    /// Whether the read bit is set.
    pub read: bool,
    /// Whether the write bit is set.
    pub write: bool,
    /// Whether the execute bit is set.
    pub exec: bool,
}

impl Perm {
    /// Builds a [`Perm`] from its three boolean components.
    #[must_use]
    pub const fn new(read: bool, write: bool, exec: bool) -> Self {
        Self { read, write, exec }
    }

    /// Returns the 3-bit octal value (`0`..=`7`) for this triple.
    #[must_use]
    pub const fn to_digit(self) -> u8 {
        (self.read as u8) << 2 | (self.write as u8) << 1 | (self.exec as u8)
    }

    /// Builds a [`Perm`] from the low three bits of `digit`.
    #[must_use]
    const fn from_digit(digit: u8) -> Self {
        Self {
            read: digit & 0b100 != 0,
            write: digit & 0b010 != 0,
            exec: digit & 0b001 != 0,
        }
    }
}

/// A Unix file permission mode (lower 12 bits of `st_mode`).
///
/// Construct one with [`Mode::from_octal`], [`Mode::parse_symbolic`], or
/// [`Mode::from_bits`]. The wrapped value is always masked to `0o7777`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Mode(u16);

impl Mode {
    /// Creates a mode from raw bits, keeping only the lower 12 bits.
    #[must_use]
    pub const fn from_bits(bits: u16) -> Self {
        Mode(bits & PERM_MASK)
    }

    /// Returns the raw 12-bit value backing this mode.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Parses an octal permission string such as `"0755"`, `"755"`, or `"4755"`.
    ///
    /// Accepts 1 to 4 octal digits. A leading `0` is optional. The value must
    /// fit in 12 bits (`<= 0o7777`).
    ///
    /// # Errors
    ///
    /// Returns [`PermError`] if the string is empty, contains a non-octal
    /// digit, is too long, or exceeds `0o7777`.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_permbits::Mode;
    /// assert_eq!(Mode::from_octal("755").unwrap().to_octal(), "0755");
    /// assert_eq!(Mode::from_octal("04755").unwrap().setuid(), true);
    /// assert!(Mode::from_octal("0888").is_err());
    /// ```
    pub fn from_octal(s: &str) -> Result<Self, PermError> {
        if s.is_empty() {
            return Err(PermError::Empty);
        }
        // At most 4 significant octal digits fit in 12 bits. Allow a single
        // optional leading "0" prefix on top of those (e.g. "0755", "00755").
        let mut value: u32 = 0;
        let mut digits = 0usize;
        for c in s.chars() {
            let d = c
                .to_digit(8)
                .ok_or(PermError::InvalidOctalDigit(c))?;
            // Skip leading zeros for the digit-count budget; they don't add range.
            if digits == 0 && d == 0 {
                // Keep value at 0 but don't count the leading zero so "0755"
                // and "755" are both accepted without tripping the length guard.
                continue;
            }
            digits += 1;
            if digits > 4 {
                return Err(PermError::OctalTooLong);
            }
            value = value * 8 + d;
        }
        if value > PERM_MASK as u32 {
            return Err(PermError::OctalOutOfRange);
        }
        Ok(Mode(value as u16))
    }

    /// Parses a symbolic permission string such as `"rwxr-xr-x"`.
    ///
    /// The string must be exactly 9 characters for the plain rwx triples, or
    /// 10 characters when the first character is a file-type indicator (any of
    /// `-`, `d`, `l`, `c`, `b`, `p`, `s`); the leading type char is ignored.
    ///
    /// Special bits are encoded in the execute slots: `s`/`S` in the owner or
    /// group execute slot sets setuid/setgid (uppercase means the execute bit
    /// is off), and `t`/`T` in the other execute slot sets the sticky bit.
    ///
    /// # Errors
    ///
    /// Returns [`PermError`] if the length is wrong or any character is invalid
    /// for its position.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_permbits::Mode;
    /// let m = Mode::parse_symbolic("rwsr-xr-x").unwrap();
    /// assert!(m.setuid());
    /// assert_eq!(m.to_octal(), "4755");
    /// ```
    pub fn parse_symbolic(s: &str) -> Result<Self, PermError> {
        if s.is_empty() {
            return Err(PermError::Empty);
        }
        let chars: Vec<char> = s.chars().collect();
        // Allow an optional leading file-type character (ls -l style).
        let body: &[char] = match chars.len() {
            9 => &chars,
            10 if is_type_char(chars[0]) => &chars[1..],
            n => return Err(PermError::SymbolicWrongLength(n)),
        };
        // Offset used only for error reporting positions.
        let offset = chars.len() - body.len();

        let mut bits: u16 = 0;

        // read/write slots for the three classes.
        for (class, base) in [(0usize, 6u16), (1, 3), (2, 0)] {
            let r = body[class * 3];
            let w = body[class * 3 + 1];
            match r {
                'r' => bits |= 0b100 << base,
                '-' => {}
                other => {
                    return Err(PermError::InvalidSymbolicChar {
                        position: offset + class * 3,
                        found: other,
                    })
                }
            }
            match w {
                'w' => bits |= 0b010 << base,
                '-' => {}
                other => {
                    return Err(PermError::InvalidSymbolicChar {
                        position: offset + class * 3 + 1,
                        found: other,
                    })
                }
            }
        }

        // Execute slots carry the special bits.
        let owner_x = body[2];
        let group_x = body[5];
        let other_x = body[8];

        parse_exec_slot(owner_x, 6, SETUID, &['x', '-', 's', 'S'], offset + 2, &mut bits)?;
        parse_exec_slot(group_x, 3, SETGID, &['x', '-', 's', 'S'], offset + 5, &mut bits)?;
        parse_exec_slot(other_x, 0, STICKY, &['x', '-', 't', 'T'], offset + 8, &mut bits)?;

        Ok(Mode(bits))
    }

    /// Formats this mode as a 4-digit octal string with a leading zero,
    /// e.g. `"0755"` or `"4755"`.
    #[must_use]
    pub fn to_octal(self) -> String {
        format!("{:04o}", self.0)
    }

    /// Formats this mode as a 9-character symbolic string, e.g. `"rwxr-xr-x"`.
    ///
    /// Special bits appear in the execute slots: `s`/`S` for setuid/setgid and
    /// `t`/`T` for sticky, where uppercase indicates the underlying execute bit
    /// is not set.
    #[must_use]
    pub fn to_symbolic(self) -> String {
        let mut out = String::with_capacity(9);
        let owner = self.owner();
        let group = self.group();
        let other = self.other();

        push_rw(&mut out, owner);
        out.push(special_exec_char(owner.exec, self.setuid(), 's'));
        push_rw(&mut out, group);
        out.push(special_exec_char(group.exec, self.setgid(), 's'));
        push_rw(&mut out, other);
        out.push(special_exec_char(other.exec, self.sticky(), 't'));

        out
    }

    /// Returns the owner (user) permission triple.
    #[must_use]
    pub const fn owner(self) -> Perm {
        Perm::from_digit((self.0 >> 6) as u8 & 0b111)
    }

    /// Returns the group permission triple.
    #[must_use]
    pub const fn group(self) -> Perm {
        Perm::from_digit((self.0 >> 3) as u8 & 0b111)
    }

    /// Returns the other (world) permission triple.
    #[must_use]
    pub const fn other(self) -> Perm {
        Perm::from_digit(self.0 as u8 & 0b111)
    }

    /// Returns `true` if the setuid bit is set.
    #[must_use]
    pub const fn setuid(self) -> bool {
        self.0 & SETUID != 0
    }

    /// Returns `true` if the setgid bit is set.
    #[must_use]
    pub const fn setgid(self) -> bool {
        self.0 & SETGID != 0
    }

    /// Returns `true` if the sticky bit is set.
    #[must_use]
    pub const fn sticky(self) -> bool {
        self.0 & STICKY != 0
    }
}

impl fmt::Display for Mode {
    /// Displays the mode in symbolic form (`rwxr-xr-x`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_symbolic())
    }
}

/// Returns `true` if `c` is a valid leading file-type indicator in `ls -l` output.
const fn is_type_char(c: char) -> bool {
    matches!(c, '-' | 'd' | 'l' | 'c' | 'b' | 'p' | 's')
}

/// Appends the read and write characters for a triple to `out`.
fn push_rw(out: &mut String, p: Perm) {
    out.push(if p.read { 'r' } else { '-' });
    out.push(if p.write { 'w' } else { '-' });
}

/// Computes the execute-slot character given the execute bit, the special bit,
/// and the lowercase special letter (`'s'` or `'t'`).
fn special_exec_char(exec: bool, special: bool, special_lower: char) -> char {
    match (special, exec) {
        (false, true) => 'x',
        (false, false) => '-',
        (true, true) => special_lower,
        (true, false) => special_lower.to_ascii_uppercase(),
    }
}

/// Parses one execute slot, updating `bits` with the execute and special bits.
///
/// `exec_base` is the bit shift for the class's execute bit; `special_mask` is
/// the special bit to set. `allowed` lists the four valid characters in order
/// `[plain-x, dash, special-on-exec, special-off-exec]`.
fn parse_exec_slot(
    c: char,
    exec_base: u16,
    special_mask: u16,
    allowed: &[char; 4],
    position: usize,
    bits: &mut u16,
) -> Result<(), PermError> {
    if c == allowed[0] {
        // plain executable, e.g. 'x'
        *bits |= 0b001 << exec_base;
    } else if c == allowed[1] {
        // no execute, no special, e.g. '-'
    } else if c == allowed[2] {
        // special + execute, e.g. 's' / 't'
        *bits |= 0b001 << exec_base;
        *bits |= special_mask;
    } else if c == allowed[3] {
        // special only, no execute, e.g. 'S' / 'T'
        *bits |= special_mask;
    } else {
        return Err(PermError::InvalidSymbolicChar { position, found: c });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_octal_basic_forms() {
        assert_eq!(Mode::from_octal("755").unwrap().bits(), 0o755);
        assert_eq!(Mode::from_octal("0755").unwrap().bits(), 0o755);
        assert_eq!(Mode::from_octal("00755").unwrap().bits(), 0o755);
        assert_eq!(Mode::from_octal("0").unwrap().bits(), 0);
        assert_eq!(Mode::from_octal("7777").unwrap().bits(), 0o7777);
        assert_eq!(Mode::from_octal("4755").unwrap().bits(), 0o4755);
    }

    #[test]
    fn from_octal_rejects_bad_input() {
        assert_eq!(Mode::from_octal(""), Err(PermError::Empty));
        assert_eq!(
            Mode::from_octal("8"),
            Err(PermError::InvalidOctalDigit('8'))
        );
        assert_eq!(
            Mode::from_octal("75x"),
            Err(PermError::InvalidOctalDigit('x'))
        );
        // 5 significant digits overflows the 12-bit budget.
        assert_eq!(Mode::from_octal("17777"), Err(PermError::OctalTooLong));
        // 4 digits that exceed 0o7777.
        assert_eq!(Mode::from_octal("0_"), Err(PermError::InvalidOctalDigit('_')));
    }

    #[test]
    fn to_octal_formats_with_leading_zero() {
        assert_eq!(Mode::from_bits(0o755).to_octal(), "0755");
        assert_eq!(Mode::from_bits(0o644).to_octal(), "0644");
        assert_eq!(Mode::from_bits(0o4755).to_octal(), "4755");
        assert_eq!(Mode::from_bits(0).to_octal(), "0000");
        assert_eq!(Mode::from_bits(0o7777).to_octal(), "7777");
    }

    #[test]
    fn symbolic_round_trip_plain() {
        for s in ["rwxr-xr-x", "rw-r--r--", "---------", "rwxrwxrwx", "r--------"] {
            let m = Mode::parse_symbolic(s).unwrap();
            assert_eq!(m.to_symbolic(), s, "round trip failed for {s}");
        }
    }

    #[test]
    fn symbolic_special_bits() {
        // setuid with execute -> 's'
        let m = Mode::parse_symbolic("rwsr-xr-x").unwrap();
        assert!(m.setuid());
        assert!(m.owner().exec);
        assert_eq!(m.to_octal(), "4755");
        assert_eq!(m.to_symbolic(), "rwsr-xr-x");

        // setgid without execute -> 'S'
        let m = Mode::parse_symbolic("rwxr-Sr-x").unwrap();
        assert!(m.setgid());
        assert!(!m.group().exec);
        assert_eq!(m.to_octal(), "2745");
        assert_eq!(m.to_symbolic(), "rwxr-Sr-x");

        // sticky with execute -> 't'
        let m = Mode::parse_symbolic("rwxrwxrwt").unwrap();
        assert!(m.sticky());
        assert!(m.other().exec);
        assert_eq!(m.to_octal(), "1777");

        // sticky without execute -> 'T'
        let m = Mode::parse_symbolic("rwxrwxrwT").unwrap();
        assert!(m.sticky());
        assert!(!m.other().exec);
        assert_eq!(m.to_octal(), "1776");
    }

    #[test]
    fn symbolic_with_type_prefix() {
        let m = Mode::parse_symbolic("drwxr-xr-x").unwrap();
        assert_eq!(m.to_octal(), "0755");
        let m = Mode::parse_symbolic("-rw-r--r--").unwrap();
        assert_eq!(m.to_octal(), "0644");
    }

    #[test]
    fn symbolic_rejects_bad_input() {
        assert_eq!(Mode::parse_symbolic(""), Err(PermError::Empty));
        assert_eq!(
            Mode::parse_symbolic("rwx"),
            Err(PermError::SymbolicWrongLength(3))
        );
        // Wrong char in a read slot.
        assert_eq!(
            Mode::parse_symbolic("xwxr-xr-x"),
            Err(PermError::InvalidSymbolicChar {
                position: 0,
                found: 'x'
            })
        );
        // 't' is not valid in the owner execute slot.
        assert_eq!(
            Mode::parse_symbolic("rwtr-xr-x"),
            Err(PermError::InvalidSymbolicChar {
                position: 2,
                found: 't'
            })
        );
        // 10 chars but invalid leading type char.
        assert_eq!(
            Mode::parse_symbolic("zrwxr-xr-x"),
            Err(PermError::SymbolicWrongLength(10))
        );
    }

    #[test]
    fn accessors_decode_classes() {
        let m = Mode::from_octal("0640").unwrap();
        assert_eq!(m.owner(), Perm::new(true, true, false));
        assert_eq!(m.group(), Perm::new(true, false, false));
        assert_eq!(m.other(), Perm::new(false, false, false));
        assert!(!m.setuid());
        assert!(!m.setgid());
        assert!(!m.sticky());
    }

    #[test]
    fn perm_digit_conversions() {
        assert_eq!(Perm::new(true, true, true).to_digit(), 7);
        assert_eq!(Perm::new(true, false, true).to_digit(), 5);
        assert_eq!(Perm::new(false, false, false).to_digit(), 0);
        assert_eq!(Mode::from_bits(0o751).owner().to_digit(), 7);
        assert_eq!(Mode::from_bits(0o751).group().to_digit(), 5);
        assert_eq!(Mode::from_bits(0o751).other().to_digit(), 1);
    }

    #[test]
    fn octal_symbolic_cross_round_trip() {
        for raw in 0u16..=0o7777 {
            let m = Mode::from_bits(raw);
            let sym = m.to_symbolic();
            let back = Mode::parse_symbolic(&sym).unwrap();
            assert_eq!(m, back, "symbolic round trip failed for {:04o}", raw);

            let oct = m.to_octal();
            let back_oct = Mode::from_octal(&oct).unwrap();
            assert_eq!(m, back_oct, "octal round trip failed for {:04o}", raw);
        }
    }

    #[test]
    fn from_bits_masks_high_bits() {
        // 0o17777 has a bit above the 12-bit window; it must be masked off.
        assert_eq!(Mode::from_bits(0o17777).bits(), 0o7777);
        assert_eq!(Mode::from_bits(0xFFFF).bits(), 0o7777);
    }

    #[test]
    fn display_uses_symbolic() {
        let m = Mode::from_octal("0755").unwrap();
        assert_eq!(format!("{m}"), "rwxr-xr-x");
    }

    #[test]
    fn error_display_is_descriptive() {
        let e = Mode::from_octal("9").unwrap_err();
        assert!(e.to_string().contains("invalid octal digit"));
        let e = Mode::parse_symbolic("zzz").unwrap_err();
        assert!(e.to_string().contains("9 or 10"));
    }
}
