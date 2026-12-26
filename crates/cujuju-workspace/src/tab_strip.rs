/// Extra space before restoring labels, matching the SolidJS strip's anti-flicker margin.
const FOLD_HYSTERESIS_PX: f32 = 8.0;

/// Ordered from most to least label detail.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum TabFold {
    #[default]
    Full,
    InactiveIcons,
    Icons,
}

impl TabFold {
    pub fn shows_name(self, active: bool) -> bool {
        self == Self::Full || (self == Self::InactiveIcons && active)
    }
}

/// Measured widths in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct TabWidths {
    pub full: f32,
    pub compact: f32,
    pub active: bool,
}

/// Choose the most informative layout that fits. With no measurement, show all names.
/// If even icons overflow, the host scrolls the strip.
pub fn plan_tab_fold(
    tabs: &[TabWidths],
    available: Option<f32>,
    trailing: f32,
    more_button: f32,
    previous: TabFold,
) -> TabFold {
    let Some(room) = available else {
        return TabFold::Full;
    };
    for fold in [TabFold::Full, TabFold::InactiveIcons] {
        let mut width = trailing;
        if fold != TabFold::Full {
            width += more_button;
        }
        for tab in tabs {
            width += if fold.shows_name(tab.active) {
                tab.full
            } else {
                tab.compact
            };
        }
        if fold < previous {
            width += FOLD_HYSTERESIS_PX;
        }
        if width <= room {
            return fold;
        }
    }
    TabFold::Icons
}

#[cfg(test)]
mod tests {
    use super::*;
    use TabFold::*;

    #[test]
    fn fold_inactive_first_and_reserve_the_more_button_only_when_folded() {
        let active = TabWidths {
            full: 100.0,
            compact: 30.0,
            active: true,
        };
        let tabs = [
            active,
            TabWidths {
                active: false,
                ..active
            },
        ];
        let plan = |room, previous| plan_tab_fold(&tabs, room, 0.0, 20.0, previous);
        assert_eq!(plan(None, Icons), Full);
        assert_eq!(plan(Some(200.0), Full), Full);
        assert_eq!(plan(Some(150.0), Full), InactiveIcons);
        assert_eq!(plan(Some(149.0), Full), Icons);
        assert_eq!(plan(Some(0.0), Full), Icons);
        assert_eq!(plan(Some(200.0), InactiveIcons), InactiveIcons);
        assert_eq!(plan(Some(208.0), InactiveIcons), Full);
        assert_eq!(plan(Some(157.0), Icons), Icons);
        assert_eq!(plan(Some(158.0), Icons), InactiveIcons);
        assert_eq!(
            plan_tab_fold(&tabs, Some(200.0), 1.0, 20.0, Full),
            InactiveIcons
        );
    }
}
