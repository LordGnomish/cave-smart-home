// Made from src/hue_lamp.rt by scripts/plain_rust.py. Change that file, not this one.
//! What a Hue lamp says about itself: whether it is on, and how bright it is.
//!
//! This only decides. It has no connection, no clock and no memory. Whoever asks has checked the connection, the
//! bridge, the time and the identity before, and hands in yes or no. What a lamp says is not what somebody has seen.
//! docs/native-proof.md says what the proof of this means, and what it does not mean.

/// Whether a report counts: the connection is good, the bridge reaches the lamp, and the report is not too old.
pub fn usable_hue_observation(
    transport_valid: bool, connected: bool, fresh: bool
) -> bool
{
    return transport_valid && connected && fresh;
}

/// What the lamp says: 0 is unknown, 1 is off, 2 is on.
pub fn hue_power_class(transport_valid: bool, connected: bool, fresh: bool, identity_verified: bool, on_present: bool, on: bool) -> u8
{
    if !usable_hue_observation(transport_valid, connected, fresh) || !identity_verified || !on_present {
        return 0;
    }
    if on {
        return 2;
    }
    return 1;
}

/// Whether the brightness that the lamp gives can be used. 10000 is full. A lamp that is off keeps its brightness.
pub fn hue_brightness_usable(transport_valid: bool, connected: bool, fresh: bool, identity_verified: bool, on_present: bool, on: bool, dimmable: bool, brightness_present: bool, brightness_basis_points: u16) -> bool
{
    return hue_power_class(transport_valid, connected, fresh, identity_verified, on_present, on) != 0 && dimmable && brightness_present && brightness_basis_points <= 10000;
}

#[test]
fn hue_off_retained_brightness() {
    assert!(hue_power_class(true, true, true, true, true, false) == 1);
    assert!(hue_brightness_usable(true, true, true, true, true, false, true, true, 7500) == true);
}

#[test]
fn hue_on_full() {
    assert!(hue_power_class(true, true, true, true, true, true) == 2);
    assert!(hue_brightness_usable(true, true, true, true, true, true, true, true, 10000) == true);
}

#[test]
fn hue_on_zero_normalized() {
    assert!(hue_power_class(true, true, true, true, true, true) == 2);
    assert!(hue_brightness_usable(true, true, true, true, true, true, true, true, 0) == true);
}

#[test]
fn hue_on_min_basis_point() {
    assert!(hue_power_class(true, true, true, true, true, true) == 2);
    assert!(hue_brightness_usable(true, true, true, true, true, true, true, true, 1) == true);
}

#[test]
fn hue_off_zero() {
    assert!(hue_power_class(true, true, true, true, true, false) == 1);
    assert!(hue_brightness_usable(true, true, true, true, true, false, true, true, 0) == true);
}

#[test]
fn hue_on_missing_brightness() {
    assert!(hue_power_class(true, true, true, true, true, true) == 2);
    assert!(hue_brightness_usable(true, true, true, true, true, true, true, false, 0) == false);
}

#[test]
fn hue_off_missing_brightness() {
    assert!(hue_power_class(true, true, true, true, true, false) == 1);
    assert!(hue_brightness_usable(true, true, true, true, true, false, true, false, 0) == false);
}

#[test]
fn hue_non_dimmable_on() {
    assert!(hue_power_class(true, true, true, true, true, true) == 2);
    assert!(hue_brightness_usable(true, true, true, true, true, true, false, false, 0) == false);
}

#[test]
fn hue_non_dimmable_spurious_brightness() {
    assert!(hue_power_class(true, true, true, true, true, false) == 1);
    assert!(hue_brightness_usable(true, true, true, true, true, false, false, true, 8000) == false);
}

#[test]
fn hue_bad_brightness_range() {
    assert!(hue_power_class(true, true, true, true, true, true) == 2);
    assert!(hue_brightness_usable(true, true, true, true, true, true, true, true, 10001) == false);
}

#[test]
fn hue_max_u16_brightness() {
    assert!(hue_power_class(true, true, true, true, true, false) == 1);
    assert!(hue_brightness_usable(true, true, true, true, true, false, true, true, 65535) == false);
}

#[test]
fn hue_missing_on() {
    assert!(hue_power_class(true, true, true, true, false, true) == 0);
    assert!(hue_brightness_usable(true, true, true, true, false, true, true, true, 10000) == false);
}

#[test]
fn hue_stale_on() {
    assert!(hue_power_class(true, true, false, true, true, true) == 0);
    assert!(hue_brightness_usable(true, true, false, true, true, true, true, true, 10000) == false);
}

#[test]
fn hue_stale_off() {
    assert!(hue_power_class(true, true, false, true, true, false) == 0);
    assert!(hue_brightness_usable(true, true, false, true, true, false, true, true, 0) == false);
}

#[test]
fn hue_disconnected_on() {
    assert!(hue_power_class(true, false, true, true, true, true) == 0);
    assert!(hue_brightness_usable(true, false, true, true, true, true, true, true, 5000) == false);
}

#[test]
fn hue_disconnected_off() {
    assert!(hue_power_class(true, false, true, true, true, false) == 0);
    assert!(hue_brightness_usable(true, false, true, true, true, false, true, true, 5000) == false);
}

#[test]
fn hue_unknown_identity() {
    assert!(hue_power_class(true, true, true, false, true, true) == 0);
    assert!(hue_brightness_usable(true, true, true, false, true, true, true, true, 5000) == false);
}

#[test]
fn hue_bad_transport() {
    assert!(hue_power_class(false, true, true, true, true, true) == 0);
    assert!(hue_brightness_usable(false, true, true, true, true, true, true, true, 5000) == false);
}

#[test]
fn hue_all_invalid() {
    assert!(hue_power_class(false, false, false, false, false, false) == 0);
    assert!(hue_brightness_usable(false, false, false, false, false, false, false, false, 65535) == false);
}

#[test]
fn hue_off_midpoint() {
    assert!(hue_power_class(true, true, true, true, true, false) == 1);
    assert!(hue_brightness_usable(true, true, true, true, true, false, true, true, 3731) == true);
}
