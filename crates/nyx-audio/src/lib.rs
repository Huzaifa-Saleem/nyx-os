//! Deterministic audio routing and volume mixer model for Nyx OS.
//!
//! This crate provides a small, pure (no I/O, no wall-clock, no randomness) model of an
//! audio subsystem. It tracks [`Device`]s (each an [`DeviceKind::Output`] or
//! [`DeviceKind::Input`]) with an independent [`Volume`], a per-application volume table,
//! and a [`Mixer`] that selects default devices and computes the *effective* loudness an
//! application hears after both the application and device volumes (and mute flags) are
//! applied.
//!
//! Volumes live in the inclusive range `0..=100`. Out-of-range values are clamped on
//! construction and on every mutation, so the model never panics on user input. Effective
//! volume is the product of the application and device volumes, normalised back into
//! `0..=100`; either side being muted yields `0`.
//!
//! # Example
//!
//! ```
//! use nyx_audio::{DeviceKind, Mixer, Volume};
//!
//! let mut mixer = Mixer::new();
//! let speakers = mixer.register("Speakers", DeviceKind::Output, Volume::new(80));
//! mixer.set_default(DeviceKind::Output, speakers).unwrap();
//!
//! // The "music" app plays at 50% of the device volume (80%).
//! mixer.set_app_volume("music", Volume::new(50));
//! assert_eq!(mixer.effective("music"), 40); // 80 * 50 / 100
//!
//! // Muting the device silences every app routed through it.
//! mixer.mute_default_output(true).unwrap();
//! assert_eq!(mixer.effective("music"), 0);
//! ```

#![forbid(unsafe_code)]

use std::collections::HashMap;

/// The largest valid volume level.
pub const MAX_VOLUME: u8 = 100;

/// Whether a [`Device`] plays audio out or captures audio in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceKind {
    /// A playback device (speakers, headphones, ...).
    Output,
    /// A capture device (microphone, line-in, ...).
    Input,
}

/// Errors returned by fallible [`Mixer`] operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioError {
    /// No device exists with the requested id.
    UnknownDevice(DeviceId),
    /// The referenced device exists but is of the wrong [`DeviceKind`].
    WrongKind {
        /// The id of the device that was referenced.
        id: DeviceId,
        /// The kind the caller expected.
        expected: DeviceKind,
        /// The kind the device actually has.
        actual: DeviceKind,
    },
    /// The requested default device of this kind has not been selected.
    NoDefault(DeviceKind),
}

impl std::fmt::Display for AudioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AudioError::UnknownDevice(id) => write!(f, "unknown device: {}", id.0),
            AudioError::WrongKind {
                id,
                expected,
                actual,
            } => write!(
                f,
                "device {} is {:?}, expected {:?}",
                id.0, actual, expected
            ),
            AudioError::NoDefault(kind) => write!(f, "no default {:?} device selected", kind),
        }
    }
}

impl std::error::Error for AudioError {}

/// An opaque, stable identifier for a registered [`Device`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId(pub u64);

/// A volume level in the inclusive range `0..=100`, with an independent mute flag.
///
/// The stored level is preserved while muted, so unmuting restores the prior loudness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume {
    level: u8,
    muted: bool,
}

impl Volume {
    /// Creates a new, unmuted volume. `level` is clamped to `0..=100`.
    pub fn new(level: u8) -> Self {
        Volume {
            level: level.min(MAX_VOLUME),
            muted: false,
        }
    }

    /// Returns the stored level (`0..=100`), ignoring the mute flag.
    pub fn level(&self) -> u8 {
        self.level
    }

    /// Returns the audible level: `0` when muted, otherwise the stored level.
    pub fn audible(&self) -> u8 {
        if self.muted {
            0
        } else {
            self.level
        }
    }

    /// Sets the level, clamping to `0..=100`. Does not change the mute flag.
    pub fn set(&mut self, level: u8) {
        self.level = level.min(MAX_VOLUME);
    }

    /// Adjusts the level by `delta`, saturating within `0..=100`.
    ///
    /// Positive values raise the volume, negative values lower it; the result never
    /// overflows or wraps. Does not change the mute flag.
    pub fn step(&mut self, delta: i16) {
        let next = i32::from(self.level) + i32::from(delta);
        let clamped = next.clamp(0, i32::from(MAX_VOLUME));
        self.level = clamped as u8;
    }

    /// Sets the mute flag.
    pub fn mute(&mut self, muted: bool) {
        self.muted = muted;
    }

    /// Toggles the mute flag and returns the new state.
    pub fn toggle_mute(&mut self) -> bool {
        self.muted = !self.muted;
        self.muted
    }

    /// Returns whether this volume is currently muted.
    pub fn is_muted(&self) -> bool {
        self.muted
    }
}

impl Default for Volume {
    /// A full-volume, unmuted level (`100`).
    fn default() -> Self {
        Volume::new(MAX_VOLUME)
    }
}

/// A registered audio device with its own [`Volume`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// The stable id assigned at registration.
    pub id: DeviceId,
    /// A human-readable device name.
    pub name: String,
    /// Whether this is an output or input device.
    pub kind: DeviceKind,
    /// The device's own volume and mute state.
    pub volume: Volume,
}

/// An audio mixer: a registry of [`Device`]s with default selection, per-app volumes,
/// and effective-volume computation.
///
/// Device ids are handed out from an internal monotonic counter, so registration is
/// deterministic and independent of any clock or randomness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mixer {
    devices: Vec<Device>,
    next_id: u64,
    default_output: Option<DeviceId>,
    default_input: Option<DeviceId>,
    app_volumes: HashMap<String, Volume>,
}

impl Mixer {
    /// Creates an empty mixer with no devices and no defaults.
    pub fn new() -> Self {
        Mixer {
            devices: Vec::new(),
            next_id: 0,
            default_output: None,
            default_input: None,
            app_volumes: HashMap::new(),
        }
    }

    /// Registers a new device and returns its freshly allocated [`DeviceId`].
    ///
    /// The first registered device of a kind does *not* automatically become the default;
    /// call [`Mixer::set_default`] explicitly.
    pub fn register(&mut self, name: &str, kind: DeviceKind, volume: Volume) -> DeviceId {
        let id = DeviceId(self.next_id);
        self.next_id += 1;
        self.devices.push(Device {
            id,
            name: name.to_string(),
            kind,
            volume,
        });
        id
    }

    /// Removes a device. If it was a default, that default is cleared.
    ///
    /// Returns the removed [`Device`], or [`AudioError::UnknownDevice`] if no such device
    /// exists.
    pub fn unregister(&mut self, id: DeviceId) -> Result<Device, AudioError> {
        let pos = self
            .devices
            .iter()
            .position(|d| d.id == id)
            .ok_or(AudioError::UnknownDevice(id))?;
        if self.default_output == Some(id) {
            self.default_output = None;
        }
        if self.default_input == Some(id) {
            self.default_input = None;
        }
        Ok(self.devices.remove(pos))
    }

    /// Returns a shared reference to a device by id, if present.
    pub fn device(&self, id: DeviceId) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == id)
    }

    /// Returns the number of registered devices.
    pub fn len(&self) -> usize {
        self.devices.len()
    }

    /// Returns whether the mixer has no registered devices.
    pub fn is_empty(&self) -> bool {
        self.devices.is_empty()
    }

    /// Lists all registered devices of the given kind, in registration order.
    pub fn devices_by_kind(&self, kind: DeviceKind) -> Vec<&Device> {
        self.devices.iter().filter(|d| d.kind == kind).collect()
    }

    /// Selects the default device for a kind.
    ///
    /// Returns [`AudioError::UnknownDevice`] if the id is unknown, or
    /// [`AudioError::WrongKind`] if the device's kind does not match `kind`.
    pub fn set_default(&mut self, kind: DeviceKind, id: DeviceId) -> Result<(), AudioError> {
        let dev = self
            .devices
            .iter()
            .find(|d| d.id == id)
            .ok_or(AudioError::UnknownDevice(id))?;
        if dev.kind != kind {
            return Err(AudioError::WrongKind {
                id,
                expected: kind,
                actual: dev.kind,
            });
        }
        match kind {
            DeviceKind::Output => self.default_output = Some(id),
            DeviceKind::Input => self.default_input = Some(id),
        }
        Ok(())
    }

    /// Returns the current default device id for a kind, if one is selected.
    pub fn default_id(&self, kind: DeviceKind) -> Option<DeviceId> {
        match kind {
            DeviceKind::Output => self.default_output,
            DeviceKind::Input => self.default_input,
        }
    }

    /// Returns the current default device for a kind, if one is selected.
    pub fn default_device(&self, kind: DeviceKind) -> Option<&Device> {
        self.default_id(kind).and_then(|id| self.device(id))
    }

    /// Sets a specific device's volume.
    ///
    /// Returns [`AudioError::UnknownDevice`] if the id is unknown.
    pub fn set_device_volume(&mut self, id: DeviceId, volume: Volume) -> Result<(), AudioError> {
        let dev = self
            .devices
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or(AudioError::UnknownDevice(id))?;
        dev.volume = volume;
        Ok(())
    }

    /// Mutes or unmutes a specific device.
    ///
    /// Returns [`AudioError::UnknownDevice`] if the id is unknown.
    pub fn mute_device(&mut self, id: DeviceId, muted: bool) -> Result<(), AudioError> {
        let dev = self
            .devices
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or(AudioError::UnknownDevice(id))?;
        dev.volume.mute(muted);
        Ok(())
    }

    /// Mutes or unmutes the default output device.
    ///
    /// Returns [`AudioError::NoDefault`] if no default output is selected.
    pub fn mute_default_output(&mut self, muted: bool) -> Result<(), AudioError> {
        let id = self
            .default_output
            .ok_or(AudioError::NoDefault(DeviceKind::Output))?;
        self.mute_device(id, muted)
    }

    /// Sets an application's volume, creating its entry if absent.
    pub fn set_app_volume(&mut self, app: &str, volume: Volume) {
        self.app_volumes.insert(app.to_string(), volume);
    }

    /// Returns an application's volume, if one has been set.
    pub fn app_volume(&self, app: &str) -> Option<Volume> {
        self.app_volumes.get(app).copied()
    }

    /// Removes an application's volume entry, returning it if it existed.
    pub fn remove_app(&mut self, app: &str) -> Option<Volume> {
        self.app_volumes.remove(app)
    }

    /// Computes the effective output volume (`0..=100`) an application hears.
    ///
    /// This is the application's volume multiplied by the default output device's volume,
    /// normalised back into `0..=100`. An unset application volume is treated as full
    /// (`100`). If either the application or the device is muted, or if there is no default
    /// output device, the result is `0`.
    pub fn effective(&self, app: &str) -> u8 {
        let device_vol = match self.default_device(DeviceKind::Output) {
            Some(dev) => dev.volume.audible(),
            None => return 0,
        };
        let app_vol = self
            .app_volumes
            .get(app)
            .map(|v| v.audible())
            .unwrap_or(MAX_VOLUME);
        scale(app_vol, device_vol)
    }
}

impl Default for Mixer {
    fn default() -> Self {
        Mixer::new()
    }
}

/// Multiplies two `0..=100` volumes into a single `0..=100` result, rounding to nearest.
fn scale(a: u8, b: u8) -> u8 {
    let product = u32::from(a) * u32::from(b);
    // Round to nearest: add half of 100 before dividing.
    let scaled = (product + 50) / 100;
    scaled.min(u32::from(MAX_VOLUME)) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_new_clamps_above_max() {
        let v = Volume::new(250);
        assert_eq!(v.level(), 100);
        assert!(!v.is_muted());
    }

    #[test]
    fn volume_set_and_step_are_clamped() {
        let mut v = Volume::new(95);
        v.step(20);
        assert_eq!(v.level(), 100); // saturates at top
        v.step(-130);
        assert_eq!(v.level(), 0); // saturates at bottom, no underflow
        v.set(60);
        assert_eq!(v.level(), 60);
        v.set(200);
        assert_eq!(v.level(), 100); // set also clamps
    }

    #[test]
    fn volume_mute_preserves_level_but_silences_audible() {
        let mut v = Volume::new(70);
        assert_eq!(v.audible(), 70);
        assert!(v.toggle_mute());
        assert!(v.is_muted());
        assert_eq!(v.audible(), 0);
        assert_eq!(v.level(), 70); // stored level untouched
        v.mute(false);
        assert_eq!(v.audible(), 70); // restored
    }

    #[test]
    fn register_assigns_monotonic_ids_and_lists_by_kind() {
        let mut m = Mixer::new();
        assert!(m.is_empty());
        let out = m.register("Speakers", DeviceKind::Output, Volume::new(80));
        let mic = m.register("Mic", DeviceKind::Input, Volume::new(50));
        let hp = m.register("Headphones", DeviceKind::Output, Volume::new(90));
        assert_eq!(out, DeviceId(0));
        assert_eq!(mic, DeviceId(1));
        assert_eq!(hp, DeviceId(2));
        assert_eq!(m.len(), 3);

        let outputs = m.devices_by_kind(DeviceKind::Output);
        assert_eq!(outputs.len(), 2);
        assert_eq!(outputs[0].name, "Speakers");
        assert_eq!(outputs[1].name, "Headphones");
        assert_eq!(m.devices_by_kind(DeviceKind::Input).len(), 1);
    }

    #[test]
    fn set_default_validates_kind_and_existence() {
        let mut m = Mixer::new();
        let out = m.register("Speakers", DeviceKind::Output, Volume::new(80));

        // Unknown id.
        assert_eq!(
            m.set_default(DeviceKind::Output, DeviceId(99)),
            Err(AudioError::UnknownDevice(DeviceId(99)))
        );
        // Wrong kind: output device requested as input default.
        assert_eq!(
            m.set_default(DeviceKind::Input, out),
            Err(AudioError::WrongKind {
                id: out,
                expected: DeviceKind::Input,
                actual: DeviceKind::Output,
            })
        );
        // Correct.
        assert_eq!(m.set_default(DeviceKind::Output, out), Ok(()));
        assert_eq!(m.default_id(DeviceKind::Output), Some(out));
        assert_eq!(m.default_device(DeviceKind::Output).unwrap().name, "Speakers");
    }

    #[test]
    fn effective_multiplies_app_and_device_volume() {
        let mut m = Mixer::new();
        let out = m.register("Speakers", DeviceKind::Output, Volume::new(80));
        m.set_default(DeviceKind::Output, out).unwrap();

        // Unset app volume => treated as full (100), so effective == device volume.
        assert_eq!(m.effective("music"), 80);

        m.set_app_volume("music", Volume::new(50));
        assert_eq!(m.effective("music"), 40); // 80 * 50 / 100

        m.set_app_volume("music", Volume::new(25));
        assert_eq!(m.effective("music"), 20); // 80 * 25 / 100

        // Rounding to nearest: 80 * 33 / 100 = 26.4 -> 26.
        m.set_app_volume("music", Volume::new(33));
        assert_eq!(m.effective("music"), 26);
    }

    #[test]
    fn effective_is_zero_when_muted_or_no_default() {
        let mut m = Mixer::new();
        // No default output at all.
        assert_eq!(m.effective("music"), 0);

        let out = m.register("Speakers", DeviceKind::Output, Volume::new(80));
        m.set_default(DeviceKind::Output, out).unwrap();
        m.set_app_volume("music", Volume::new(50));
        assert_eq!(m.effective("music"), 40);

        // Device muted => silence.
        m.mute_default_output(true).unwrap();
        assert_eq!(m.effective("music"), 0);
        m.mute_default_output(false).unwrap();
        assert_eq!(m.effective("music"), 40);

        // App muted => silence even with loud device.
        let mut app_vol = Volume::new(50);
        app_vol.mute(true);
        m.set_app_volume("music", app_vol);
        assert_eq!(m.effective("music"), 0);
    }

    #[test]
    fn mute_default_output_requires_a_default() {
        let mut m = Mixer::new();
        assert_eq!(
            m.mute_default_output(true),
            Err(AudioError::NoDefault(DeviceKind::Output))
        );
    }

    #[test]
    fn set_device_volume_and_mute_validate_id() {
        let mut m = Mixer::new();
        let out = m.register("Speakers", DeviceKind::Output, Volume::new(80));

        assert_eq!(
            m.set_device_volume(DeviceId(7), Volume::new(10)),
            Err(AudioError::UnknownDevice(DeviceId(7)))
        );
        assert_eq!(
            m.mute_device(DeviceId(7), true),
            Err(AudioError::UnknownDevice(DeviceId(7)))
        );

        m.set_device_volume(out, Volume::new(30)).unwrap();
        assert_eq!(m.device(out).unwrap().volume.level(), 30);
        m.mute_device(out, true).unwrap();
        assert!(m.device(out).unwrap().volume.is_muted());
    }

    #[test]
    fn unregister_clears_defaults_and_returns_device() {
        let mut m = Mixer::new();
        let out = m.register("Speakers", DeviceKind::Output, Volume::new(80));
        m.set_default(DeviceKind::Output, out).unwrap();
        assert_eq!(m.default_id(DeviceKind::Output), Some(out));

        let removed = m.unregister(out).unwrap();
        assert_eq!(removed.name, "Speakers");
        assert_eq!(m.default_id(DeviceKind::Output), None);
        assert!(m.is_empty());

        assert_eq!(
            m.unregister(out),
            Err(AudioError::UnknownDevice(out))
        );
    }

    #[test]
    fn app_volume_lifecycle() {
        let mut m = Mixer::new();
        assert_eq!(m.app_volume("game"), None);
        m.set_app_volume("game", Volume::new(70));
        assert_eq!(m.app_volume("game"), Some(Volume::new(70)));
        let removed = m.remove_app("game");
        assert_eq!(removed, Some(Volume::new(70)));
        assert_eq!(m.app_volume("game"), None);
        assert_eq!(m.remove_app("game"), None);
    }

    #[test]
    fn scale_helper_clamps_and_rounds() {
        assert_eq!(scale(100, 100), 100);
        assert_eq!(scale(0, 100), 0);
        assert_eq!(scale(50, 50), 25);
        assert_eq!(scale(33, 80), 26); // 26.4 -> 26
        assert_eq!(scale(99, 99), 98); // 98.01 -> 98
    }

    #[test]
    fn error_display_is_human_readable() {
        let e = AudioError::NoDefault(DeviceKind::Input);
        assert_eq!(e.to_string(), "no default Input device selected");
        let e = AudioError::UnknownDevice(DeviceId(4));
        assert_eq!(e.to_string(), "unknown device: 4");
    }
}
