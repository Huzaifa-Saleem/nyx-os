//! Deterministic battery and power-state model for Nyx OS.
//!
//! This crate provides a small, pure (no I/O, no wall-clock, no randomness) model of a
//! machine's power subsystem: where power is coming from ([`PowerSource`]), how hot the
//! system is running ([`ThermalState`]), and the state of the [`Battery`] itself.
//!
//! All percentages are clamped to the valid `0..=100` range on construction, and every
//! runtime calculation is fallible-by-`Option` rather than panicking. Time-based estimates
//! are computed purely from explicit power figures supplied by the caller, so results are
//! fully reproducible.
//!
//! # Example
//!
//! ```
//! use nyx_power::{Battery, PowerSource};
//!
//! let bat = Battery::new(87, PowerSource::Battery, false, 50_000, 43_500, 120);
//! // 87% of capacity, drawing 10_000 mW -> remaining runtime.
//! let mins = bat.time_remaining_mins(10_000).unwrap();
//! assert_eq!(bat.summary(), format!("87% — {}:{:02} remaining", mins / 60, mins % 60));
//! assert!(!bat.is_low());
//! ```

/// Where the system is currently drawing power from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    /// Connected to wall/AC power (adapter present).
    Ac,
    /// Running on the internal battery.
    Battery,
}

/// Coarse thermal pressure level, used to decide throttling policy.
///
/// Ordered from coolest ([`ThermalState::Nominal`]) to hottest
/// ([`ThermalState::Critical`]); the derived `Ord` follows that ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ThermalState {
    /// Comfortable operating temperature; no action needed.
    Nominal,
    /// Slightly warm; light mitigation may begin.
    Fair,
    /// Hot; meaningful throttling expected.
    Serious,
    /// Dangerously hot; aggressive throttling or shutdown.
    Critical,
}

impl ThermalState {
    /// Returns `true` when the thermal state warrants throttling
    /// (anything at or above [`ThermalState::Serious`]).
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_power::ThermalState;
    /// assert!(!ThermalState::Fair.should_throttle());
    /// assert!(ThermalState::Critical.should_throttle());
    /// ```
    pub fn should_throttle(self) -> bool {
        self >= ThermalState::Serious
    }
}

/// Charge level (in whole percent) at or below which the battery is "low".
const LOW_BATTERY_THRESHOLD_PCT: u8 = 20;

/// Charge level (in whole percent) at or below which low-power mode is advised.
const LOW_POWER_MODE_THRESHOLD_PCT: u8 = 15;

/// A snapshot of a battery's state.
///
/// Construct with [`Battery::new`], which clamps `charge_pct` into `0..=100`. Capacity
/// figures are expressed in milliwatt-hours (mWh) and power figures in milliwatts (mW).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Battery {
    /// Current charge as a whole percentage in `0..=100`.
    pub charge_pct: u8,
    /// The active power source for the system.
    pub source: PowerSource,
    /// Whether the battery is currently taking on charge.
    pub charging: bool,
    /// Factory ("design") capacity in milliwatt-hours.
    pub design_capacity_mwh: u32,
    /// Present full-charge capacity in milliwatt-hours (degrades with age).
    pub current_capacity_mwh: u32,
    /// Number of completed charge cycles.
    pub cycle_count: u32,
}

impl Battery {
    /// Creates a new [`Battery`], clamping `charge_pct` into the valid `0..=100` range.
    ///
    /// All other fields are stored as supplied; capacities are in mWh.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_power::{Battery, PowerSource};
    /// // 150 is clamped down to 100.
    /// let bat = Battery::new(150, PowerSource::Ac, true, 50_000, 49_000, 30);
    /// assert_eq!(bat.charge_pct, 100);
    /// ```
    pub fn new(
        charge_pct: u8,
        source: PowerSource,
        charging: bool,
        design_capacity_mwh: u32,
        current_capacity_mwh: u32,
        cycle_count: u32,
    ) -> Self {
        Battery {
            charge_pct: charge_pct.min(100),
            source,
            charging,
            design_capacity_mwh,
            current_capacity_mwh,
            cycle_count,
        }
    }

    /// Battery health as a percentage of design capacity, rounded to the nearest percent
    /// and clamped to `0..=100`.
    ///
    /// Returns `None` if `design_capacity_mwh` is zero (health is undefined). A
    /// `current_capacity_mwh` exceeding the design capacity is treated as 100%.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_power::{Battery, PowerSource};
    /// let bat = Battery::new(80, PowerSource::Battery, false, 50_000, 45_000, 200);
    /// assert_eq!(bat.health_pct(), Some(90));
    /// ```
    pub fn health_pct(&self) -> Option<u8> {
        if self.design_capacity_mwh == 0 {
            return None;
        }
        // Round to nearest percent using integer arithmetic, widening to u64 to avoid overflow.
        let numerator = self.current_capacity_mwh as u64 * 100;
        let pct = (numerator + self.design_capacity_mwh as u64 / 2) / self.design_capacity_mwh as u64;
        Some(pct.min(100) as u8)
    }

    /// Returns `true` if the charge is at or below the low-battery threshold (20%) while
    /// running on battery power.
    ///
    /// On AC power the battery is never considered "low".
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_power::{Battery, PowerSource};
    /// let bat = Battery::new(18, PowerSource::Battery, false, 50_000, 48_000, 10);
    /// assert!(bat.is_low());
    /// ```
    pub fn is_low(&self) -> bool {
        self.source == PowerSource::Battery && self.charge_pct <= LOW_BATTERY_THRESHOLD_PCT
    }

    /// Returns `true` if the system should switch into low-power mode: running on battery,
    /// not charging, and at or below 15% charge.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_power::{Battery, PowerSource};
    /// let bat = Battery::new(12, PowerSource::Battery, false, 50_000, 48_000, 10);
    /// assert!(bat.should_enter_low_power_mode());
    /// ```
    pub fn should_enter_low_power_mode(&self) -> bool {
        self.source == PowerSource::Battery
            && !self.charging
            && self.charge_pct <= LOW_POWER_MODE_THRESHOLD_PCT
    }

    /// Energy currently stored, in milliwatt-hours, derived from `charge_pct` and
    /// `current_capacity_mwh`.
    fn stored_energy_mwh(&self) -> u64 {
        self.current_capacity_mwh as u64 * self.charge_pct as u64 / 100
    }

    /// Estimated minutes of runtime remaining at a constant `draw_mw` draw (milliwatts).
    ///
    /// Returns `None` if `draw_mw` is zero (infinite runtime) or if the stored energy is
    /// zero. The estimate is `stored_energy_mwh / draw_mw * 60`, computed purely from the
    /// supplied draw so the result is deterministic.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_power::{Battery, PowerSource};
    /// let bat = Battery::new(50, PowerSource::Battery, false, 60_000, 60_000, 0);
    /// // 30_000 mWh stored at a 30_000 mW draw -> 60 minutes.
    /// assert_eq!(bat.time_remaining_mins(30_000), Some(60));
    /// ```
    pub fn time_remaining_mins(&self, draw_mw: u32) -> Option<u32> {
        if draw_mw == 0 {
            return None;
        }
        let stored = self.stored_energy_mwh();
        if stored == 0 {
            return None;
        }
        // minutes = energy[mWh] / power[mW] * 60. Compute as (energy * 60) / power in u64.
        let mins = stored * 60 / draw_mw as u64;
        Some(mins.min(u32::MAX as u64) as u32)
    }

    /// Estimated minutes until fully charged at a constant `charge_mw` input (milliwatts).
    ///
    /// Returns `None` if `charge_mw` is zero, if the battery is already full, or if the
    /// current capacity is zero. The estimate is based on the remaining energy needed to
    /// reach `current_capacity_mwh`.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_power::{Battery, PowerSource};
    /// let bat = Battery::new(50, PowerSource::Ac, true, 60_000, 60_000, 0);
    /// // 30_000 mWh needed at 30_000 mW -> 60 minutes.
    /// assert_eq!(bat.time_to_full_mins(30_000), Some(60));
    /// ```
    pub fn time_to_full_mins(&self, charge_mw: u32) -> Option<u32> {
        if charge_mw == 0 || self.charge_pct >= 100 || self.current_capacity_mwh == 0 {
            return None;
        }
        let needed = self.current_capacity_mwh as u64 - self.stored_energy_mwh();
        if needed == 0 {
            return None;
        }
        let mins = needed * 60 / charge_mw as u64;
        Some(mins.min(u32::MAX as u64) as u32)
    }

    /// A short human-readable summary such as `"87% — 4:21 remaining"`.
    ///
    /// The time component reflects context: while charging and not yet full it shows
    /// time-to-full as `"… until full"`; while discharging on battery it shows
    /// runtime-remaining. When the battery is full, or no time estimate is available
    /// (e.g. zero stored energy), only the percentage is shown. A nominal reference power
    /// of 10_000 mW is used for the estimate so that `summary` stays a pure, argument-free
    /// convenience.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_power::{Battery, PowerSource};
    /// let bat = Battery::new(100, PowerSource::Ac, false, 50_000, 50_000, 5);
    /// assert_eq!(bat.summary(), "100%");
    /// ```
    pub fn summary(&self) -> String {
        /// Reference power (mW) used by [`Battery::summary`] for its estimate.
        const REFERENCE_POWER_MW: u32 = 10_000;

        let (mins, suffix) = if self.charge_pct >= 100 {
            // Fully charged: show only the percentage regardless of source.
            (None, "remaining")
        } else if self.charging {
            (self.time_to_full_mins(REFERENCE_POWER_MW), "until full")
        } else {
            (self.time_remaining_mins(REFERENCE_POWER_MW), "remaining")
        };

        match mins {
            Some(m) => format!("{}% — {}:{:02} {}", self.charge_pct, m / 60, m % 60, suffix),
            None => format!("{}%", self.charge_pct),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_clamps_charge_percentage() {
        let bat = Battery::new(255, PowerSource::Ac, true, 50_000, 50_000, 0);
        assert_eq!(bat.charge_pct, 100);

        let bat2 = Battery::new(0, PowerSource::Battery, false, 50_000, 50_000, 0);
        assert_eq!(bat2.charge_pct, 0);

        let bat3 = Battery::new(73, PowerSource::Battery, false, 50_000, 50_000, 0);
        assert_eq!(bat3.charge_pct, 73);
    }

    #[test]
    fn health_pct_rounds_and_clamps() {
        // 45000 / 50000 = 90%.
        let bat = Battery::new(80, PowerSource::Battery, false, 50_000, 45_000, 200);
        assert_eq!(bat.health_pct(), Some(90));

        // Over-capacity clamps to 100.
        let over = Battery::new(80, PowerSource::Battery, false, 50_000, 60_000, 200);
        assert_eq!(over.health_pct(), Some(100));

        // Rounding: 12345/50000 = 24.69% -> 25.
        let rounded = Battery::new(50, PowerSource::Battery, false, 50_000, 12_345, 0);
        assert_eq!(rounded.health_pct(), Some(25));
    }

    #[test]
    fn health_pct_handles_zero_design_capacity() {
        let bat = Battery::new(50, PowerSource::Battery, false, 0, 10_000, 0);
        assert_eq!(bat.health_pct(), None);
    }

    #[test]
    fn is_low_only_on_battery_at_or_below_threshold() {
        let low = Battery::new(20, PowerSource::Battery, false, 50_000, 50_000, 0);
        assert!(low.is_low());

        let just_above = Battery::new(21, PowerSource::Battery, false, 50_000, 50_000, 0);
        assert!(!just_above.is_low());

        // Same low charge but on AC -> not low.
        let on_ac = Battery::new(5, PowerSource::Ac, true, 50_000, 50_000, 0);
        assert!(!on_ac.is_low());
    }

    #[test]
    fn low_power_mode_requires_battery_not_charging_and_low() {
        let yes = Battery::new(15, PowerSource::Battery, false, 50_000, 50_000, 0);
        assert!(yes.should_enter_low_power_mode());

        // Charging -> no.
        let charging = Battery::new(10, PowerSource::Battery, true, 50_000, 50_000, 0);
        assert!(!charging.should_enter_low_power_mode());

        // Above threshold -> no.
        let above = Battery::new(16, PowerSource::Battery, false, 50_000, 50_000, 0);
        assert!(!above.should_enter_low_power_mode());

        // On AC -> no.
        let ac = Battery::new(5, PowerSource::Ac, false, 50_000, 50_000, 0);
        assert!(!ac.should_enter_low_power_mode());
    }

    #[test]
    fn time_remaining_computes_and_handles_edges() {
        let bat = Battery::new(50, PowerSource::Battery, false, 60_000, 60_000, 0);
        // 30_000 mWh at 30_000 mW -> 60 min.
        assert_eq!(bat.time_remaining_mins(30_000), Some(60));
        // Zero draw -> None.
        assert_eq!(bat.time_remaining_mins(0), None);

        // Zero stored energy -> None.
        let empty = Battery::new(0, PowerSource::Battery, false, 60_000, 60_000, 0);
        assert_eq!(empty.time_remaining_mins(10_000), None);
    }

    #[test]
    fn time_to_full_computes_and_handles_edges() {
        let bat = Battery::new(50, PowerSource::Ac, true, 60_000, 60_000, 0);
        // Needs 30_000 mWh at 30_000 mW -> 60 min.
        assert_eq!(bat.time_to_full_mins(30_000), Some(60));

        // Already full -> None.
        let full = Battery::new(100, PowerSource::Ac, true, 60_000, 60_000, 0);
        assert_eq!(full.time_to_full_mins(30_000), None);

        // Zero charge power -> None.
        assert_eq!(bat.time_to_full_mins(0), None);
    }

    #[test]
    fn summary_formats_remaining_charging_and_bare() {
        // Discharging on battery: shows remaining at the 10_000 mW reference.
        let dis = Battery::new(87, PowerSource::Battery, false, 50_000, 43_500, 120);
        let mins = dis.time_remaining_mins(10_000).unwrap();
        assert_eq!(
            dis.summary(),
            format!("87% — {}:{:02} remaining", mins / 60, mins % 60)
        );

        // Charging on AC, not full: shows "until full".
        let chg = Battery::new(50, PowerSource::Ac, true, 50_000, 50_000, 0);
        assert!(chg.summary().contains("until full"));

        // Full -> bare percentage.
        let full = Battery::new(100, PowerSource::Ac, false, 50_000, 50_000, 5);
        assert_eq!(full.summary(), "100%");
    }

    #[test]
    fn thermal_state_ordering_and_throttle() {
        assert!(ThermalState::Nominal < ThermalState::Fair);
        assert!(ThermalState::Serious < ThermalState::Critical);
        assert!(!ThermalState::Nominal.should_throttle());
        assert!(!ThermalState::Fair.should_throttle());
        assert!(ThermalState::Serious.should_throttle());
        assert!(ThermalState::Critical.should_throttle());
    }

    #[test]
    fn power_source_equality() {
        assert_eq!(PowerSource::Ac, PowerSource::Ac);
        assert_ne!(PowerSource::Ac, PowerSource::Battery);
    }
}
