//! The part of a dock a host saves.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

pub const DOCK_LAYOUT_VERSION: u64 = 1;

/// Which panels are open, pinned and sized, and their order. Serializes as the saved form.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DockLayout {
    version: u64,
    /// In the order the panels were opened.
    pub open: Vec<String>,
    /// In the order the panels were pinned.
    pub pinned: Vec<String>,
    pub order: Vec<String>,
    /// Pixels along the dock's axis.
    pub sizes: BTreeMap<String, f64>,
}

impl Default for DockLayout {
    fn default() -> Self {
        Self {
            version: DOCK_LAYOUT_VERSION,
            open: Vec::new(),
            pinned: Vec::new(),
            order: Vec::new(),
            sizes: BTreeMap::new(),
        }
    }
}

impl DockLayout {
    /// Reads a saved layout. `None` for another version. Unreadable entries are left out.
    pub fn from_saved(saved: &Value) -> Option<Self> {
        if saved.get("version").and_then(Value::as_f64) != Some(DOCK_LAYOUT_VERSION as f64) {
            return None;
        }
        let ids = |key: &str| {
            let mut ids: Vec<String> = Vec::new();
            for id in saved
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(id) = id.as_str().filter(|id| !ids.iter().any(|kept| kept == id)) {
                    ids.push(id.to_owned());
                }
            }
            ids
        };
        let sizes = saved.get("sizes").and_then(Value::as_object);
        Some(Self {
            version: DOCK_LAYOUT_VERSION,
            open: ids("open"),
            pinned: ids("pinned"),
            order: ids("order"),
            sizes: sizes
                .into_iter()
                .flatten()
                .filter_map(|(id, size)| Some((id.clone(), size.as_f64()?)))
                .filter(|(_, size)| size.is_finite())
                .collect(),
        })
    }
}
