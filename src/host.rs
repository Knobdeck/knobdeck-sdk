//! Host calls: what only KnobDeck itself can do, asked for over the protocol (`host_call`).
//!
//! `send_keys`: keystrokes must come from the app (on Linux, from KnobDeck's uinput device).
//! `toast`, `app_state` and `open_overlay` need a host that lists the matching feature in `hello`; on an older one
//! `toast` writes to the plugin log and the others return an error. Focusing apps and listing
//! installed apps happen in the plugin's own process through [`crate::os`].

use crate::error::{Error, Result};
use crate::log::log;
use crate::runtime::global;
use knobdeck_protocol::device::{DeviceAttach, DeviceCommand};
use knobdeck_protocol::{features, host_calls, AppState, Notify, OpenOverlay};
use serde_json::{json, Value};

fn call(method: &str, params: Value) -> Result<Value> {
    global()
        .ok_or_else(|| Error::msg("KnobDeck host bridge is not connected"))?
        .host_call(method, params)
}

/// Ask the host to press a key combination (e.g. `"ctrl+shift+m"`).
pub fn send_keys(keys: &str) -> Result {
    let keys = keys.trim();
    if keys.is_empty() {
        return Err(Error::msg("send_keys requires a non-empty key string"));
    }
    log(format!("host.send_keys({keys})"));
    call(host_calls::SEND_KEYS, json!({"keys": keys})).map(|_| ())
}

/// Show the user a short message from this plugin ("Copied", "Recording started"). On a KnobDeck
/// without the `notify` feature the message goes to the plugin log instead, so calling it is
/// always safe.
pub fn toast(message: &str) -> Result {
    notify(message, None)
}

/// Like [`toast`], styled as an error.
pub fn toast_error(message: &str) -> Result {
    notify(message, Some("error"))
}

fn notify(message: &str, level: Option<&str>) -> Result {
    let rt = global().ok_or_else(|| Error::msg("KnobDeck host bridge is not connected"))?;
    if !rt.has_feature(features::NOTIFY) {
        log(format!("toast ({}): {message}", level.unwrap_or("info")));
        return Ok(());
    }
    let params = Notify { message: message.to_string(), level: level.map(str::to_string) };
    rt.host_call(host_calls::NOTIFY, serde_json::to_value(params).expect("serializes")).map(|_| ())
}

/// KnobDeck's OS, version and whether the overlay is open. Errors on a host without `app_state`.
pub fn app_state() -> Result<AppState> {
    let rt = global().ok_or_else(|| Error::msg("KnobDeck host bridge is not connected"))?;
    if !rt.has_feature(features::APP_STATE) {
        return Err(Error::msg("this KnobDeck is too old for app_state; update KnobDeck"));
    }
    let v = rt.host_call(host_calls::APP_STATE, json!({}))?;
    serde_json::from_value(v).map_err(|e| Error::msg(format!("app_state: unexpected answer ({e})")))
}

/// Open the overlay: on `profile_id`, or on the profile the user's auto-open rules pick when `None`.
/// `Ok(true)` when it opened, `Ok(false)` when it was already open. KnobDeck refuses unknown
/// profiles and calls closer than a few seconds apart; an older KnobDeck returns an error.
pub fn open_overlay(profile_id: Option<&str>) -> Result<bool> {
    let rt = global().ok_or_else(|| Error::msg("KnobDeck host bridge is not connected"))?;
    if !rt.has_feature(features::OPEN_OVERLAY) {
        return Err(Error::msg("this KnobDeck is too old to open the overlay for a plugin; update KnobDeck"));
    }
    let params = OpenOverlay { profile_id: profile_id.map(str::to_string) };
    let v = rt.host_call(host_calls::OPEN_OVERLAY, serde_json::to_value(params).expect("serializes"))?;
    Ok(v.as_bool().unwrap_or(false))
}

fn device_call(method: &str, params: Value) -> Result<Value> {
    let rt = global().ok_or_else(|| Error::msg("KnobDeck host bridge is not connected"))?;
    if !rt.has_feature(features::DEVICE) {
        return Err(Error::msg("this KnobDeck is too old for hardware devices; update KnobDeck"));
    }
    rt.host_call(method, params)
}

/// A device is plugged in (or found at start). It appears in KnobDeck's Devices, off until the user
/// switches it on; `layout` must be one the plugin declared with [`crate::Plugin::device_layout`].
pub fn device_attach(attach: &DeviceAttach) -> Result {
    device_call(host_calls::DEVICE_ATTACH, serde_json::to_value(attach).expect("serializes")).map(|_| ())
}

/// The device is gone (unplugged). KnobDeck keeps its settings.
pub fn device_detach(device_id: &str) -> Result {
    device_call(host_calls::DEVICE_DETACH, json!({ "device_id": device_id })).map(|_| ())
}

/// What a device asks or its user did: `deck_view_open` (then the host sends the deck as device
/// events) or `deck_view_intent` (`{intent: "press", tile}`, `{intent: "dial_turn", tile, ticks}`, ...).
/// Fails while the user has the device switched off.
pub fn device_command(device_id: &str, cmd: &str, params: Value) -> Result<Value> {
    let c = DeviceCommand { device_id: device_id.to_owned(), cmd: cmd.to_owned(), params };
    device_call(host_calls::DEVICE_COMMAND, serde_json::to_value(c).expect("serializes"))
}
