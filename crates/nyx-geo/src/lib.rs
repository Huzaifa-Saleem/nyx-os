//! # nyx-geo
//!
//! Deterministic geographic coordinate math built on pure `std`.
//!
//! This crate models points on the Earth's surface with [`LatLon`] and provides
//! great-circle calculations using the spherical Earth model with a mean radius
//! of [`EARTH_RADIUS_M`] (6 371 008.8 m, the IUGG mean radius R1):
//!
//! * [`LatLon::haversine_m`] — great-circle distance in meters.
//! * [`LatLon::bearing_deg`] — initial compass bearing in degrees (`0..360`).
//! * [`LatLon::destination`] — the point reached by travelling a distance along a bearing.
//! * [`LatLon::midpoint`] — the great-circle half-way point.
//!
//! A [`BoundingBox`] groups a south-west and north-east corner and answers
//! point-in-box queries with [`BoundingBox::contains`], supporting boxes that
//! straddle the ±180° antimeridian.
//!
//! All functions are deterministic: they take their inputs explicitly and use no
//! clock or randomness, so identical inputs always produce identical outputs.
//!
//! ## Example
//!
//! ```
//! use nyx_geo::LatLon;
//!
//! // London and Paris.
//! let london = LatLon::new(51.5074, -0.1278).unwrap();
//! let paris = LatLon::new(48.8566, 2.3522).unwrap();
//!
//! // Great-circle distance is about 343 km.
//! let d = london.haversine_m(&paris);
//! assert!((d - 343_556.0).abs() < 1_000.0);
//!
//! // Travelling that distance along the initial bearing lands on Paris.
//! let b = london.bearing_deg(&paris);
//! let arrival = london.destination(b, d);
//! assert!((arrival.lat - paris.lat).abs() < 1e-6);
//! assert!((arrival.lon - paris.lon).abs() < 1e-6);
//! ```

#![forbid(unsafe_code)]

/// Mean radius of the Earth in meters (IUGG mean radius R1).
pub const EARTH_RADIUS_M: f64 = 6_371_008.8;

/// A geographic coordinate expressed in decimal degrees.
///
/// Latitude is positive north of the equator, longitude positive east of the
/// prime meridian. Values are always within `lat ∈ [-90, 90]` and
/// `lon ∈ [-180, 180]` because they can only be built through [`LatLon::new`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatLon {
    /// Latitude in decimal degrees, within `[-90, 90]`.
    pub lat: f64,
    /// Longitude in decimal degrees, within `[-180, 180]`.
    pub lon: f64,
}

impl LatLon {
    /// Creates a coordinate, validating that `lat ∈ [-90, 90]` and
    /// `lon ∈ [-180, 180]`.
    ///
    /// Returns [`None`] when either value is out of range or not finite (NaN or
    /// infinity).
    ///
    /// ```
    /// use nyx_geo::LatLon;
    /// assert!(LatLon::new(0.0, 0.0).is_some());
    /// assert!(LatLon::new(91.0, 0.0).is_none());
    /// assert!(LatLon::new(0.0, f64::NAN).is_none());
    /// ```
    pub fn new(lat: f64, lon: f64) -> Option<LatLon> {
        if lat.is_finite()
            && lon.is_finite()
            && (-90.0..=90.0).contains(&lat)
            && (-180.0..=180.0).contains(&lon)
        {
            Some(LatLon { lat, lon })
        } else {
            None
        }
    }

    /// Great-circle distance to `other` in meters, using the haversine formula
    /// on a sphere of radius [`EARTH_RADIUS_M`].
    ///
    /// With `φ` latitude and `λ` longitude in radians:
    ///
    /// ```text
    /// a = sin²(Δφ/2) + cos φ₁ · cos φ₂ · sin²(Δλ/2)
    /// c = 2 · atan2(√a, √(1 − a))
    /// d = R · c
    /// ```
    ///
    /// The result is always finite and non-negative; the distance from a point
    /// to itself is `0.0`.
    ///
    /// ```
    /// use nyx_geo::LatLon;
    /// let a = LatLon::new(0.0, 0.0).unwrap();
    /// let b = LatLon::new(0.0, 0.0).unwrap();
    /// assert_eq!(a.haversine_m(&b), 0.0);
    /// ```
    pub fn haversine_m(&self, other: &LatLon) -> f64 {
        let phi1 = self.lat.to_radians();
        let phi2 = other.lat.to_radians();
        let d_phi = (other.lat - self.lat).to_radians();
        let d_lambda = (other.lon - self.lon).to_radians();

        let sin_dphi = (d_phi / 2.0).sin();
        let sin_dlambda = (d_lambda / 2.0).sin();

        let a =
            sin_dphi * sin_dphi + phi1.cos() * phi2.cos() * sin_dlambda * sin_dlambda;
        // Clamp guards against tiny FP excursions outside [0, 1].
        let a = a.clamp(0.0, 1.0);
        let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
        EARTH_RADIUS_M * c
    }

    /// Initial great-circle (forward azimuth) bearing toward `other`, in degrees
    /// normalized to `[0, 360)`.
    ///
    /// `0°` is true north, increasing clockwise (`90°` east, `180°` south,
    /// `270°` west). With `φ` latitude and `λ` longitude in radians:
    ///
    /// ```text
    /// θ = atan2( sin Δλ · cos φ₂,
    ///            cos φ₁ · sin φ₂ − sin φ₁ · cos φ₂ · cos Δλ )
    /// ```
    ///
    /// then converted to degrees and wrapped into `[0, 360)`. When both points
    /// are identical the bearing is defined here as `0.0`.
    ///
    /// ```
    /// use nyx_geo::LatLon;
    /// let a = LatLon::new(0.0, 0.0).unwrap();
    /// let east = LatLon::new(0.0, 1.0).unwrap();
    /// assert!((a.bearing_deg(&east) - 90.0).abs() < 1e-9);
    /// ```
    pub fn bearing_deg(&self, other: &LatLon) -> f64 {
        let phi1 = self.lat.to_radians();
        let phi2 = other.lat.to_radians();
        let d_lambda = (other.lon - self.lon).to_radians();

        let y = d_lambda.sin() * phi2.cos();
        let x = phi1.cos() * phi2.sin() - phi1.sin() * phi2.cos() * d_lambda.cos();
        let theta = y.atan2(x).to_degrees();
        // Wrap into [0, 360); rem_euclid keeps the result non-negative.
        theta.rem_euclid(360.0)
    }

    /// The point reached by starting at `self` and travelling `distance_m`
    /// meters along the initial `bearing_deg` (degrees clockwise from north)
    /// over a sphere of radius [`EARTH_RADIUS_M`].
    ///
    /// With angular distance `δ = distance / R`, bearing `θ`, start latitude
    /// `φ₁` and longitude `λ₁`:
    ///
    /// ```text
    /// φ₂ = asin( sin φ₁ · cos δ + cos φ₁ · sin δ · cos θ )
    /// λ₂ = λ₁ + atan2( sin θ · sin δ · cos φ₁,
    ///                  cos δ − sin φ₁ · sin φ₂ )
    /// ```
    ///
    /// The returned latitude is clamped to `[-90, 90]` and the longitude is
    /// normalized to `[-180, 180]`, so the result is always a valid coordinate.
    /// A non-finite `bearing_deg` or `distance_m` leaves the start point
    /// unchanged.
    ///
    /// ```
    /// use nyx_geo::LatLon;
    /// let start = LatLon::new(0.0, 0.0).unwrap();
    /// // 0 meters returns the same point.
    /// assert_eq!(start.destination(45.0, 0.0), start);
    /// ```
    pub fn destination(&self, bearing_deg: f64, distance_m: f64) -> LatLon {
        if !bearing_deg.is_finite() || !distance_m.is_finite() {
            return *self;
        }

        let delta = distance_m / EARTH_RADIUS_M;
        let theta = bearing_deg.to_radians();
        let phi1 = self.lat.to_radians();
        let lambda1 = self.lon.to_radians();

        let sin_phi2 =
            phi1.sin() * delta.cos() + phi1.cos() * delta.sin() * theta.cos();
        let phi2 = sin_phi2.clamp(-1.0, 1.0).asin();

        let y = theta.sin() * delta.sin() * phi1.cos();
        let x = delta.cos() - phi1.sin() * phi2.sin();
        let lambda2 = lambda1 + y.atan2(x);

        let lat = phi2.to_degrees().clamp(-90.0, 90.0);
        let lon = normalize_lon(lambda2.to_degrees());
        // Inputs are validated, math keeps values in range, so this is always Some.
        LatLon::new(lat, lon).unwrap_or(*self)
    }

    /// Great-circle midpoint between `self` and `other`.
    ///
    /// With latitudes `φ₁`, `φ₂`, longitudes `λ₁`, `λ₂` and `Δλ = λ₂ − λ₁` in
    /// radians:
    ///
    /// ```text
    /// Bx = cos φ₂ · cos Δλ
    /// By = cos φ₂ · sin Δλ
    /// φm = atan2( sin φ₁ + sin φ₂,
    ///             √((cos φ₁ + Bx)² + By²) )
    /// λm = λ₁ + atan2(By, cos φ₁ + Bx)
    /// ```
    ///
    /// The returned coordinate is always valid (latitude clamped, longitude
    /// normalized).
    ///
    /// ```
    /// use nyx_geo::LatLon;
    /// let a = LatLon::new(0.0, 0.0).unwrap();
    /// let b = LatLon::new(0.0, 2.0).unwrap();
    /// let m = a.midpoint(&b);
    /// assert!((m.lat).abs() < 1e-9);
    /// assert!((m.lon - 1.0).abs() < 1e-9);
    /// ```
    pub fn midpoint(&self, other: &LatLon) -> LatLon {
        let phi1 = self.lat.to_radians();
        let phi2 = other.lat.to_radians();
        let lambda1 = self.lon.to_radians();
        let d_lambda = (other.lon - self.lon).to_radians();

        let bx = phi2.cos() * d_lambda.cos();
        let by = phi2.cos() * d_lambda.sin();

        let phi_m = (phi1.sin() + phi2.sin())
            .atan2(((phi1.cos() + bx).powi(2) + by * by).sqrt());
        let lambda_m = lambda1 + by.atan2(phi1.cos() + bx);

        let lat = phi_m.to_degrees().clamp(-90.0, 90.0);
        let lon = normalize_lon(lambda_m.to_degrees());
        LatLon::new(lat, lon).unwrap_or(*self)
    }
}

/// Normalizes a longitude in degrees into the half-open range `[-180, 180)`,
/// then maps the single edge case `-180` to `180` so the inclusive
/// [`LatLon::new`] range is honoured.
fn normalize_lon(lon: f64) -> f64 {
    // Shift to [0, 360), back to [-180, 180).
    let wrapped = (lon + 180.0).rem_euclid(360.0) - 180.0;
    // rem_euclid yields -180 for inputs landing exactly on the boundary; present
    // it as +180 which is also valid and avoids surprising sign flips.
    if wrapped == -180.0 {
        180.0
    } else {
        wrapped
    }
}

/// An axis-aligned geographic rectangle defined by its south-west and
/// north-east corners.
///
/// A box may straddle the ±180° antimeridian: when the south-west longitude is
/// greater than the north-east longitude the box is treated as wrapping across
/// the antimeridian (for example `lon ∈ [170, -170]` covers the 20° strip
/// around 180°).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundingBox {
    /// South-west (minimum-latitude) corner.
    pub south_west: LatLon,
    /// North-east (maximum-latitude) corner.
    pub north_east: LatLon,
}

impl BoundingBox {
    /// Builds a bounding box from its south-west and north-east corners.
    ///
    /// Returns [`None`] if the south-west latitude exceeds the north-east
    /// latitude, since latitude never wraps. Longitudes may be given in either
    /// order; equal longitudes describe a zero-width box while `sw.lon > ne.lon`
    /// describes a box wrapping the antimeridian.
    ///
    /// ```
    /// use nyx_geo::{BoundingBox, LatLon};
    /// let sw = LatLon::new(-1.0, -1.0).unwrap();
    /// let ne = LatLon::new(1.0, 1.0).unwrap();
    /// assert!(BoundingBox::new(sw, ne).is_some());
    /// // Inverted latitude is rejected.
    /// assert!(BoundingBox::new(ne, sw).is_none());
    /// ```
    pub fn new(south_west: LatLon, north_east: LatLon) -> Option<BoundingBox> {
        if south_west.lat <= north_east.lat {
            Some(BoundingBox {
                south_west,
                north_east,
            })
        } else {
            None
        }
    }

    /// Returns `true` if `point` lies within this box (corners inclusive).
    ///
    /// Latitude must fall in `[sw.lat, ne.lat]`. Longitude membership accounts
    /// for antimeridian-wrapping boxes: when `sw.lon <= ne.lon` the longitude
    /// must be in `[sw.lon, ne.lon]`; otherwise it must be in
    /// `[sw.lon, 180]` or `[-180, ne.lon]`.
    ///
    /// ```
    /// use nyx_geo::{BoundingBox, LatLon};
    /// let sw = LatLon::new(0.0, 170.0).unwrap();
    /// let ne = LatLon::new(10.0, -170.0).unwrap(); // wraps the antimeridian
    /// let bb = BoundingBox::new(sw, ne).unwrap();
    /// assert!(bb.contains(&LatLon::new(5.0, 179.0).unwrap()));
    /// assert!(bb.contains(&LatLon::new(5.0, -179.0).unwrap()));
    /// assert!(!bb.contains(&LatLon::new(5.0, 0.0).unwrap()));
    /// ```
    pub fn contains(&self, point: &LatLon) -> bool {
        let lat_ok = point.lat >= self.south_west.lat && point.lat <= self.north_east.lat;
        if !lat_ok {
            return false;
        }

        if self.south_west.lon <= self.north_east.lon {
            point.lon >= self.south_west.lon && point.lon <= self.north_east.lon
        } else {
            // Antimeridian-wrapping box.
            point.lon >= self.south_west.lon || point.lon <= self.north_east.lon
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asserts two floats are within `eps`.
    fn approx(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn new_validates_ranges() {
        assert!(LatLon::new(0.0, 0.0).is_some());
        assert!(LatLon::new(90.0, 180.0).is_some());
        assert!(LatLon::new(-90.0, -180.0).is_some());
        // Out of range.
        assert!(LatLon::new(90.1, 0.0).is_none());
        assert!(LatLon::new(-90.1, 0.0).is_none());
        assert!(LatLon::new(0.0, 180.1).is_none());
        assert!(LatLon::new(0.0, -180.1).is_none());
        // Non-finite.
        assert!(LatLon::new(f64::NAN, 0.0).is_none());
        assert!(LatLon::new(0.0, f64::INFINITY).is_none());
    }

    #[test]
    fn haversine_zero_for_same_point() {
        let p = LatLon::new(12.34, 56.78).unwrap();
        assert_eq!(p.haversine_m(&p), 0.0);
    }

    #[test]
    fn haversine_known_distance_london_paris() {
        let london = LatLon::new(51.5074, -0.1278).unwrap();
        let paris = LatLon::new(48.8566, 2.3522).unwrap();
        let d = london.haversine_m(&paris);
        // Reference value ~343.5 km.
        assert!(approx(d, 343_556.0, 1_000.0), "got {d}");
        // Symmetry.
        assert!(approx(d, paris.haversine_m(&london), 1e-6));
    }

    #[test]
    fn haversine_one_degree_latitude() {
        // One degree of latitude is ~111 km on the mean-radius sphere.
        let a = LatLon::new(0.0, 0.0).unwrap();
        let b = LatLon::new(1.0, 0.0).unwrap();
        let expected = EARTH_RADIUS_M * 1.0_f64.to_radians();
        assert!(approx(a.haversine_m(&b), expected, 1e-3));
    }

    #[test]
    fn bearing_cardinal_directions() {
        let origin = LatLon::new(0.0, 0.0).unwrap();
        let north = LatLon::new(1.0, 0.0).unwrap();
        let east = LatLon::new(0.0, 1.0).unwrap();
        let south = LatLon::new(-1.0, 0.0).unwrap();
        let west = LatLon::new(0.0, -1.0).unwrap();
        assert!(approx(origin.bearing_deg(&north), 0.0, 1e-9));
        assert!(approx(origin.bearing_deg(&east), 90.0, 1e-9));
        assert!(approx(origin.bearing_deg(&south), 180.0, 1e-9));
        assert!(approx(origin.bearing_deg(&west), 270.0, 1e-9));
    }

    #[test]
    fn bearing_is_normalized_into_range() {
        let a = LatLon::new(10.0, 20.0).unwrap();
        let b = LatLon::new(-30.0, -150.0).unwrap();
        let bearing = a.bearing_deg(&b);
        assert!((0.0..360.0).contains(&bearing), "got {bearing}");
    }

    #[test]
    fn destination_roundtrips_with_distance_and_bearing() {
        let start = LatLon::new(51.5074, -0.1278).unwrap();
        let target = LatLon::new(48.8566, 2.3522).unwrap();
        let dist = start.haversine_m(&target);
        let bearing = start.bearing_deg(&target);
        let arrived = start.destination(bearing, dist);
        assert!(approx(arrived.lat, target.lat, 1e-6), "lat {}", arrived.lat);
        assert!(approx(arrived.lon, target.lon, 1e-6), "lon {}", arrived.lon);
    }

    #[test]
    fn destination_zero_distance_is_identity() {
        let p = LatLon::new(33.0, 44.0).unwrap();
        assert_eq!(p.destination(123.0, 0.0), p);
        // Non-finite inputs leave the point unchanged.
        assert_eq!(p.destination(f64::NAN, 100.0), p);
        assert_eq!(p.destination(90.0, f64::INFINITY), p);
    }

    #[test]
    fn destination_normalizes_longitude_across_antimeridian() {
        let start = LatLon::new(0.0, 179.0).unwrap();
        // Head east ~300 km, should cross the antimeridian into negative lon.
        let dest = start.destination(90.0, 300_000.0);
        assert!(dest.lon < 0.0, "expected wrap, got {}", dest.lon);
        assert!((-180.0..=180.0).contains(&dest.lon));
        assert!((-90.0..=90.0).contains(&dest.lat));
    }

    #[test]
    fn midpoint_of_two_points_on_equator() {
        let a = LatLon::new(0.0, 0.0).unwrap();
        let b = LatLon::new(0.0, 2.0).unwrap();
        let m = a.midpoint(&b);
        assert!(approx(m.lat, 0.0, 1e-9), "lat {}", m.lat);
        assert!(approx(m.lon, 1.0, 1e-9), "lon {}", m.lon);
    }

    #[test]
    fn midpoint_is_equidistant_from_endpoints() {
        let a = LatLon::new(10.0, 10.0).unwrap();
        let b = LatLon::new(40.0, 70.0).unwrap();
        let m = a.midpoint(&b);
        let da = a.haversine_m(&m);
        let db = b.haversine_m(&m);
        assert!(approx(da, db, 1.0), "da {da} db {db}");
    }

    #[test]
    fn bounding_box_new_rejects_inverted_latitude() {
        let sw = LatLon::new(10.0, 0.0).unwrap();
        let ne = LatLon::new(0.0, 10.0).unwrap();
        assert!(BoundingBox::new(sw, ne).is_none());
        assert!(BoundingBox::new(ne, sw).is_some());
    }

    #[test]
    fn bounding_box_contains_inclusive_corners() {
        let sw = LatLon::new(-1.0, -2.0).unwrap();
        let ne = LatLon::new(3.0, 4.0).unwrap();
        let bb = BoundingBox::new(sw, ne).unwrap();
        assert!(bb.contains(&LatLon::new(0.0, 0.0).unwrap()));
        assert!(bb.contains(&sw));
        assert!(bb.contains(&ne));
        assert!(!bb.contains(&LatLon::new(5.0, 0.0).unwrap()));
        assert!(!bb.contains(&LatLon::new(0.0, 5.0).unwrap()));
    }

    #[test]
    fn bounding_box_wraps_antimeridian() {
        let sw = LatLon::new(0.0, 170.0).unwrap();
        let ne = LatLon::new(10.0, -170.0).unwrap();
        let bb = BoundingBox::new(sw, ne).unwrap();
        assert!(bb.contains(&LatLon::new(5.0, 175.0).unwrap()));
        assert!(bb.contains(&LatLon::new(5.0, -175.0).unwrap()));
        assert!(bb.contains(&LatLon::new(5.0, 180.0).unwrap()));
        assert!(!bb.contains(&LatLon::new(5.0, 0.0).unwrap()));
        assert!(!bb.contains(&LatLon::new(15.0, 175.0).unwrap()));
    }

    #[test]
    fn normalize_lon_handles_boundaries() {
        assert_eq!(normalize_lon(180.0), 180.0);
        assert_eq!(normalize_lon(-180.0), 180.0);
        assert_eq!(normalize_lon(0.0), 0.0);
        assert!(approx(normalize_lon(190.0), -170.0, 1e-9));
        assert!(approx(normalize_lon(-190.0), 170.0, 1e-9));
        assert!(approx(normalize_lon(540.0), 180.0, 1e-9));
    }

    #[test]
    fn derived_traits_work() {
        let p = LatLon::new(1.0, 2.0).unwrap();
        let q = p; // Copy
        assert_eq!(p, q.clone()); // Clone + PartialEq
        let bb = BoundingBox::new(
            LatLon::new(0.0, 0.0).unwrap(),
            LatLon::new(1.0, 1.0).unwrap(),
        )
        .unwrap();
        assert_eq!(format!("{bb:?}").is_empty(), false); // Debug
    }
}
