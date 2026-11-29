//! Hardware devices behind a plugin (feature [`device`](crate::features::DEVICE)).
//!
//! A device plugin (a USB deck, say) has no actions of its own. Its manifest declares the profile
//! layouts its devices use (`device.profile_types`); at run time it tells the host which devices
//! are plugged in and relays what their users do, and the host answers with what the device
//! shows. To the host a device is a client like a phone: the commands are the phone's
//! (`deck_view_open`, `deck_view_intent`), the events are the phone's (`deck-view`, `deck-tiles`,
//! `theme`), and the plugin turns them into pixels and the device's own input into intents.
//!
//! Plugin → host: the `device_attach`, `device_detach` and `device_command` host calls
//! ([`crate::host_calls`]). Host → plugin: [`DeviceEvent`] frames.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(feature = "schema")]
use schemars::JsonSchema;

/// `params` of the `device_attach` host call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct DeviceAttach {
    /// Stable for one physical device across plugging and restarts (its serial number, normally):
    /// the host keeps the device's profile settings under it.
    pub device_id: String,
    /// The `id` of one of the manifest's `device.profile_types` layouts; the host's profile type is
    /// `<plugin id>:<layout>`.
    pub layout: String,
    /// What the user sees in Devices: the model's name, e.g. what the plugin calls the device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The device model, for logs and the Devices card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// `params` of the `device_command` host call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct DeviceCommand {
    /// A device attached before.
    pub device_id: String,
    /// `deck_view_open` (the device wants its deck: it then gets `deck-view` / `deck-tiles` events)
    /// or `deck_view_intent`. Others are refused.
    pub cmd: String,
    /// The command's params, as a phone sends them (`{intent: "press", tile}`, ...).
    #[serde(default)]
    pub params: Value,
}

/// An image a device event names, once per image the device does not have yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct DeviceAsset {
    /// What the event's tiles call it.
    pub id: String,
    /// `image/png` (an icon, or a frames atlas).
    pub mime: String,
    /// The image file's bytes, base64.
    pub data: String,
}

/// The body of the `device_event` frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct DeviceEvent {
    pub device_id: String,
    /// `deck-view`, `deck-tiles` or `theme`: the events a phone gets.
    pub event: String,
    /// The event's payload, as a phone gets it.
    #[serde(default)]
    pub payload: Value,
    /// The images the payload names that this device does not have yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assets: Vec<DeviceAsset>,
}

/// What a region of a device layout is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RegionKind {
    /// A grid of keys, `cols × rows`, row-major.
    Keys,
    /// A bank of `count` hardware dials; with a `display` each has a read-only screen the host fills.
    Dials,
}

/// One part of a device layout (manifest `device.profile_types[].regions[]`). A profile of the
/// layout's type is the usual 8-wide grid of 64 cells; the regions sit in it from the top down,
/// each starting on the row after the one before (keys take their `rows`, a bank of dials one
/// row), from the left. The cells a region doesn't cover are unused.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct Region {
    /// Lowercase `a-z 0-9 - _ .`, e.g. `keys`, `dials`.
    pub id: String,
    #[serde(rename = "type")]
    pub kind: RegionKind,
    /// Keys: the grid.
    #[serde(default)]
    pub cols: u8,
    #[serde(default)]
    pub rows: u8,
    /// Dials: how many.
    #[serde(default)]
    pub count: u8,
    /// Dials: what shows their state (`strip`, `screen`, ...). Absent = no display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    /// The item kinds a cell of this region can hold: `button`, `toggle`, `multi`, `hold`, `folder`,
    /// `link`, `slider`, `dynamic_wheel`, `dial`, `dial_slot`.
    #[serde(default)]
    pub kinds: Vec<String>,
}

impl Region {
    /// The region's width and height in cells of the profile's grid.
    pub fn size(&self) -> (usize, usize) {
        match self.kind {
            RegionKind::Keys => (usize::from(self.cols), usize::from(self.rows)),
            RegionKind::Dials => (usize::from(self.count), 1),
        }
    }

    /// How many cells the region has.
    pub fn slots(&self) -> usize {
        let (c, r) = self.size();
        c * r
    }
}

/// A profile layout a device plugin declares (manifest `device.profile_types[]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub struct LayoutDecl {
    /// The layout's own id, naming what the device has (`keys4x2-dials4`); the host's type id is
    /// `<plugin id>:<id>`, so two plugins can offer the same layout and stay apart.
    pub id: String,
    /// Shown in the editor and Devices.
    pub label: String,
    pub regions: Vec<Region>,
    /// How the editor draws this layout: a static HTML fragment (no scripts) the plugin owns, so a
    /// hardware deck can look like the device. The host mounts it in place of its own 8x8 grid and
    /// puts the tiles in it:
    /// - the root element carries `data-w` / `data-h`, the design size in units; the host sets the
    ///   CSS variable `--u` (px per unit) to fit the available space, so sizes are `calc(var(--u) * N)`;
    /// - `data-region="<region id>" data-index="<n>"` marks cell `n` of a region (keys row-major,
    ///   dials left to right): where it is dropped on, selected and dragged from. The host draws the
    ///   cell's tile there, taking its size and corner radius from the element, unless the cell has
    ///   a separate display:
    /// - `data-show-region` / `data-show-index` mark that display (a dial is dropped on its knob and
    ///   shown in its strip section). The host draws the tile there, read-only.
    /// Everything else (background, body, decorations) is the plugin's CSS/SVG. At most 128 KB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas: Option<String>,
}

/// The largest canvas fragment the host takes.
pub const MAX_CANVAS_BYTES: usize = 128 * 1024;
