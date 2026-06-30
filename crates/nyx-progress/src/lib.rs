//! Deterministic text progress indicators for Nyx OS.
//!
//! This crate renders progress bars, spinners, and ETA strings as plain text.
//! It performs **rendering only**: there are no threads, no wall-clock reads,
//! and no randomness. All time, ticks, and counts are explicit inputs, so the
//! same arguments always produce the same output.
//!
//! # Example
//!
//! ```
//! use nyx_progress::{bar, bar_pct, ProgressBar, Spinner, format_eta};
//!
//! // A simple half-full bar of width 10.
//! assert_eq!(bar(0.5, 10), "[#####-----]");
//! assert_eq!(bar_pct(0.5, 10), "[#####-----] 50%");
//!
//! // A stateful bar tracking 5 of 10 units.
//! let mut pb = ProgressBar::new(10);
//! pb.set(5);
//! assert_eq!(pb.render(4), "[##  ] 50% (5/10)");
//!
//! // Spinner frames are a pure function of the tick index.
//! let sp = Spinner::ascii();
//! assert_eq!(sp.frame(0), '|');
//!
//! // ETA is derived from work done, total work, and elapsed seconds.
//! assert_eq!(format_eta(5, 10, 10), "00:00:10");
//! ```

#![forbid(unsafe_code)]

/// The character used for filled segments of a bar.
const FILLED: char = '#';
/// The character used for empty segments of a bar.
const EMPTY: char = '-';

/// Clamp a fraction into the inclusive range `0.0..=1.0`.
///
/// Non-finite values (`NaN`, infinities) are treated as `0.0` so callers never
/// observe a panic or a nonsensical bar.
fn clamp_fraction(fraction: f64) -> f64 {
    if !fraction.is_finite() || fraction < 0.0 {
        0.0
    } else if fraction > 1.0 {
        1.0
    } else {
        fraction
    }
}

/// Compute how many of `width` cells should be filled for `fraction`.
fn filled_cells(fraction: f64, width: usize) -> usize {
    let f = clamp_fraction(fraction);
    // Round to nearest cell; guaranteed within `0..=width` because `f <= 1.0`.
    let filled = (f * width as f64).round() as usize;
    filled.min(width)
}

/// Render a progress bar like `"[#####-----]"`.
///
/// `fraction` is clamped to `0.0..=1.0` (non-finite values become `0.0`).
/// A `width` of `0` produces `"[]"`.
///
/// # Examples
///
/// ```
/// use nyx_progress::bar;
/// assert_eq!(bar(0.0, 10), "[----------]");
/// assert_eq!(bar(1.0, 10), "[##########]");
/// assert_eq!(bar(0.5, 10), "[#####-----]");
/// assert_eq!(bar(2.0, 4), "[####]"); // clamped
/// ```
pub fn bar(fraction: f64, width: usize) -> String {
    let filled = filled_cells(fraction, width);
    let empty = width - filled;
    let mut s = String::with_capacity(width + 2);
    s.push('[');
    for _ in 0..filled {
        s.push(FILLED);
    }
    for _ in 0..empty {
        s.push(EMPTY);
    }
    s.push(']');
    s
}

/// Render a percentage value `0..=100` as a string from a clamped fraction.
fn percent(fraction: f64) -> u32 {
    (clamp_fraction(fraction) * 100.0).round() as u32
}

/// Render a progress bar with an appended percentage, like `"[#####-----] 50%"`.
///
/// The percentage is the clamped fraction rounded to the nearest whole percent.
///
/// # Examples
///
/// ```
/// use nyx_progress::bar_pct;
/// assert_eq!(bar_pct(0.5, 10), "[#####-----] 50%");
/// assert_eq!(bar_pct(0.426, 10), "[####------] 43%");
/// assert_eq!(bar_pct(1.0, 4), "[####] 100%");
/// ```
pub fn bar_pct(fraction: f64, width: usize) -> String {
    let mut s = bar(fraction, width);
    s.push(' ');
    s.push_str(&percent(fraction).to_string());
    s.push('%');
    s
}

/// A stateful progress bar tracking `current` out of `total` units of work.
///
/// The struct stores no time and performs no I/O; rendering is a pure function
/// of its fields and the requested width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressBar {
    total: u64,
    current: u64,
}

impl ProgressBar {
    /// Create a new bar with the given `total` and `current` set to `0`.
    ///
    /// A `total` of `0` represents an empty job; its fraction is `0.0`.
    pub fn new(total: u64) -> Self {
        ProgressBar { total, current: 0 }
    }

    /// The total number of units of work.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// The current number of completed units (never exceeds `total`).
    pub fn current(&self) -> u64 {
        self.current
    }

    /// Set the current progress, saturating at `total`.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_progress::ProgressBar;
    /// let mut pb = ProgressBar::new(10);
    /// pb.set(3);
    /// assert_eq!(pb.current(), 3);
    /// pb.set(99); // saturates
    /// assert_eq!(pb.current(), 10);
    /// ```
    pub fn set(&mut self, current: u64) {
        self.current = current.min(self.total);
    }

    /// Increment the current progress by `delta`, saturating at `total`.
    ///
    /// Saturating arithmetic means a huge `delta` can never overflow.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_progress::ProgressBar;
    /// let mut pb = ProgressBar::new(10);
    /// pb.inc(4);
    /// pb.inc(4);
    /// assert_eq!(pb.current(), 8);
    /// pb.inc(u64::MAX); // saturates at total
    /// assert_eq!(pb.current(), 10);
    /// ```
    pub fn inc(&mut self, delta: u64) {
        self.current = self.current.saturating_add(delta).min(self.total);
    }

    /// The completion fraction in `0.0..=1.0`.
    ///
    /// A `total` of `0` yields `0.0` rather than dividing by zero.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_progress::ProgressBar;
    /// let mut pb = ProgressBar::new(8);
    /// pb.set(2);
    /// assert_eq!(pb.fraction(), 0.25);
    /// assert_eq!(ProgressBar::new(0).fraction(), 0.0);
    /// ```
    pub fn fraction(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.current as f64 / self.total as f64
        }
    }

    /// Whether the job is complete (`current == total` with a non-zero total).
    pub fn is_finished(&self) -> bool {
        self.total > 0 && self.current >= self.total
    }

    /// Render the bar with percentage and counts, like `"[##  ] 50% (5/10)"`.
    ///
    /// Filled cells use `#`, empty cells use a space, and the trailing tuple
    /// shows `current/total`.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_progress::ProgressBar;
    /// let mut pb = ProgressBar::new(10);
    /// pb.set(5);
    /// assert_eq!(pb.render(4), "[##  ] 50% (5/10)");
    /// ```
    pub fn render(&self, width: usize) -> String {
        let frac = self.fraction();
        let filled = filled_cells(frac, width);
        let empty = width - filled;
        let mut s = String::new();
        s.push('[');
        for _ in 0..filled {
            s.push(FILLED);
        }
        for _ in 0..empty {
            s.push(' ');
        }
        s.push(']');
        s.push(' ');
        s.push_str(&percent(frac).to_string());
        s.push_str("% (");
        s.push_str(&self.current.to_string());
        s.push('/');
        s.push_str(&self.total.to_string());
        s.push(')');
        s
    }
}

/// A text spinner whose frame is a pure function of a tick index.
///
/// Two built-in styles are provided: [`Spinner::ascii`] (`| / - \`) and
/// [`Spinner::braille`] (rotating braille dots). The frame for any tick is the
/// tick taken modulo the number of frames, so output is fully deterministic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spinner {
    frames: &'static [char],
}

/// ASCII spinner frames.
const ASCII_FRAMES: &[char] = &['|', '/', '-', '\\'];
/// Braille spinner frames.
const BRAILLE_FRAMES: &[char] = &['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];

impl Spinner {
    /// Create an ASCII spinner cycling through `| / - \`.
    pub fn ascii() -> Self {
        Spinner {
            frames: ASCII_FRAMES,
        }
    }

    /// Create a braille spinner cycling through rotating dot patterns.
    pub fn braille() -> Self {
        Spinner {
            frames: BRAILLE_FRAMES,
        }
    }

    /// The number of distinct frames in this spinner.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Whether the spinner has no frames (never true for the built-in styles).
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// The frame character for `tick`, wrapping via `tick % len`.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_progress::Spinner;
    /// let sp = Spinner::ascii();
    /// assert_eq!(sp.frame(0), '|');
    /// assert_eq!(sp.frame(1), '/');
    /// assert_eq!(sp.frame(4), '|'); // wraps around
    /// ```
    pub fn frame(&self, tick: usize) -> char {
        // `frames` is always non-empty for built-in constructors; guard anyway.
        if self.frames.is_empty() {
            ' '
        } else {
            self.frames[tick % self.frames.len()]
        }
    }
}

/// Format a duration in seconds as `"HH:MM:SS"`.
fn format_hms(total_secs: u64) -> String {
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let seconds = total_secs % 60;
    format!("{:02}:{:02}:{:02}", hours, minutes, seconds)
}

/// Estimate remaining time and format it as `"HH:MM:SS"`.
///
/// Given `done` units completed out of `total` in `elapsed_secs` seconds, this
/// linearly extrapolates the time for the remaining `total - done` units. All
/// inputs are explicit, so the result is deterministic.
///
/// Edge cases:
/// - `done == 0` or `elapsed_secs == 0` returns `"--:--:--"` (rate unknown).
/// - `done >= total` returns `"00:00:00"` (already complete).
///
/// # Examples
///
/// ```
/// use nyx_progress::format_eta;
/// // Half done in 10s => ~10s remaining.
/// assert_eq!(format_eta(5, 10, 10), "00:00:10");
/// // Nothing measurable yet.
/// assert_eq!(format_eta(0, 10, 10), "--:--:--");
/// // Finished.
/// assert_eq!(format_eta(10, 10, 42), "00:00:00");
/// ```
pub fn format_eta(done: u64, total: u64, elapsed_secs: u64) -> String {
    if total == 0 || done >= total {
        return "00:00:00".to_string();
    }
    if done == 0 || elapsed_secs == 0 {
        return "--:--:--".to_string();
    }
    let remaining = total - done;
    // seconds_per_unit = elapsed / done; eta = remaining * elapsed / done.
    // Use u128 for the intermediate product to avoid overflow, then round.
    let numerator = remaining as u128 * elapsed_secs as u128;
    let eta_secs = ((numerator * 2 + done as u128) / (2 * done as u128)) as u64;
    format_hms(eta_secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_basic_and_bounds() {
        assert_eq!(bar(0.0, 10), "[----------]");
        assert_eq!(bar(1.0, 10), "[##########]");
        assert_eq!(bar(0.5, 10), "[#####-----]");
        // Width zero yields just the brackets.
        assert_eq!(bar(0.5, 0), "[]");
    }

    #[test]
    fn bar_clamps_out_of_range_and_non_finite() {
        // Negative and >1 fractions clamp.
        assert_eq!(bar(-3.0, 4), "[----]");
        assert_eq!(bar(5.0, 4), "[####]");
        // Non-finite values are treated as 0.0 (no panic), so they render empty.
        assert_eq!(bar(f64::NAN, 4), "[----]");
        assert_eq!(bar(f64::INFINITY, 4), "[----]");
        assert_eq!(bar(f64::NEG_INFINITY, 4), "[----]");
    }

    #[test]
    fn bar_pct_appends_rounded_percent() {
        assert_eq!(bar_pct(0.5, 10), "[#####-----] 50%");
        assert_eq!(bar_pct(0.426, 10), "[####------] 43%");
        assert_eq!(bar_pct(0.0, 4), "[----] 0%");
        assert_eq!(bar_pct(1.0, 4), "[####] 100%");
        // Clamp also applies to the percentage.
        assert_eq!(bar_pct(2.0, 4), "[####] 100%");
    }

    #[test]
    fn progress_bar_set_inc_saturate() {
        let mut pb = ProgressBar::new(10);
        assert_eq!(pb.current(), 0);
        pb.inc(3);
        assert_eq!(pb.current(), 3);
        pb.inc(4);
        assert_eq!(pb.current(), 7);
        pb.set(99); // saturates at total
        assert_eq!(pb.current(), 10);
        assert!(pb.is_finished());
        // Saturating add never overflows.
        let mut pb2 = ProgressBar::new(5);
        pb2.inc(u64::MAX);
        assert_eq!(pb2.current(), 5);
    }

    #[test]
    fn progress_bar_fraction_and_zero_total() {
        let mut pb = ProgressBar::new(8);
        pb.set(2);
        assert_eq!(pb.fraction(), 0.25);
        // Zero total never divides by zero.
        let empty = ProgressBar::new(0);
        assert_eq!(empty.fraction(), 0.0);
        assert!(!empty.is_finished());
    }

    #[test]
    fn progress_bar_render_format() {
        let mut pb = ProgressBar::new(10);
        pb.set(5);
        assert_eq!(pb.render(4), "[##  ] 50% (5/10)");
        pb.set(0);
        assert_eq!(pb.render(4), "[    ] 0% (0/10)");
        pb.set(10);
        assert_eq!(pb.render(4), "[####] 100% (10/10)");
    }

    #[test]
    fn spinner_ascii_wraps() {
        let sp = Spinner::ascii();
        assert_eq!(sp.len(), 4);
        assert!(!sp.is_empty());
        assert_eq!(sp.frame(0), '|');
        assert_eq!(sp.frame(1), '/');
        assert_eq!(sp.frame(2), '-');
        assert_eq!(sp.frame(3), '\\');
        // Wraps deterministically.
        assert_eq!(sp.frame(4), '|');
        assert_eq!(sp.frame(9), '/');
    }

    #[test]
    fn spinner_braille_distinct_frames() {
        let sp = Spinner::braille();
        assert_eq!(sp.len(), 10);
        assert_eq!(sp.frame(0), '⠋');
        assert_eq!(sp.frame(10), '⠋'); // wraps
        // First and last frames differ.
        assert_ne!(sp.frame(0), sp.frame(9));
    }

    #[test]
    fn eta_typical_and_edges() {
        // Half done in 10s => ~10s remaining.
        assert_eq!(format_eta(5, 10, 10), "00:00:10");
        // Unknown rate.
        assert_eq!(format_eta(0, 10, 10), "--:--:--");
        assert_eq!(format_eta(5, 10, 0), "--:--:--");
        // Complete / past-complete / zero total.
        assert_eq!(format_eta(10, 10, 42), "00:00:00");
        assert_eq!(format_eta(20, 10, 42), "00:00:00");
        assert_eq!(format_eta(1, 0, 42), "00:00:00");
    }

    #[test]
    fn eta_hms_rollover() {
        // 1 of 2 done in 7322s => ~7322s remaining = 02:02:02.
        assert_eq!(format_eta(1, 2, 7322), "02:02:02");
        // Large remaining work, big but non-overflowing product.
        assert_eq!(format_eta(1, 3601, 1), "01:00:00");
    }

    #[test]
    fn equality_and_clone_derives() {
        let a = ProgressBar::new(5);
        let b = a.clone();
        assert_eq!(a, b);
        assert_eq!(Spinner::ascii(), Spinner::ascii());
        assert_ne!(Spinner::ascii(), Spinner::braille());
    }
}
