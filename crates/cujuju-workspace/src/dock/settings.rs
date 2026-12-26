//! Everything a host saves about a dock: its layout and where detached windows last were.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use super::layout::DockLayout;
use super::windows::WindowGeometry;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DockSettings {
    pub layout: DockLayout,
    /// By panel id.
    pub windows: BTreeMap<String, WindowGeometry>,
}

impl DockSettings {
    /// `None` without a readable layout. Unreadable windows are left out.
    pub fn from_saved(saved: &Value) -> Option<Self> {
        let windows = saved.get("windows").and_then(Value::as_object);
        Some(Self {
            layout: DockLayout::from_saved(saved.get("layout")?)?,
            windows: windows
                .into_iter()
                .flatten()
                .filter_map(|(id, saved)| Some((id.clone(), WindowGeometry::from_saved(saved)?)))
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_window_does_not_cost_the_layout() {
        let mut settings = DockSettings::default();
        settings.layout.open.push("files".into());
        settings.windows.insert(
            "files".into(),
            WindowGeometry::new(-40.0, 10.0, 520.0, 680.0).unwrap(),
        );
        let mut saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(DockSettings::from_saved(&saved).as_ref(), Some(&settings));

        saved["windows"]["output"] = "nonsense".into();
        assert_eq!(DockSettings::from_saved(&saved), Some(settings));
        saved["layout"]["version"] = 9.into();
        assert_eq!(DockSettings::from_saved(&saved), None);
    }
}
