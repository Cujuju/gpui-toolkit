use super::*;
use crate::{
    a11y::test_probe::{ObservedNode, capture},
    controls::*,
    input::TextInput,
};
use cujuju_core::{
    TriState, TriStateSelection, chips::ChipOption, date::CalendarDate, number::NumberSpec,
};
use gpui::{Entity, Role, Toggled};

fn find_node<'a>(nodes: &'a [ObservedNode], role: Role, label: &str) -> &'a ObservedNode {
    nodes
        .iter()
        .find(|node| node.role == role && node.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("missing {role:?} {label:?} in {nodes:#?}"))
}

fn assert_no_synthetic_nodes(tree: &str) {
    assert!(!tree.contains("\"synthetic\": true"), "{tree}");
}

#[gpui::test]
fn disabled_controls_expose_accesskit_state_and_live_changes(cx: &mut TestAppContext) {
    struct State {
        disabled: bool,
        log: Log<&'static str>,
    }
    let state = State {
        disabled: true,
        log: Log::default(),
    };
    let (view, ref mut cx) = open(cx, state, |state, _, _| {
        let (chip_log, seg_log, toggle_log) =
            (state.log.clone(), state.log.clone(), state.log.clone());
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                tri_state_chip(
                    "enabled-chip",
                    "Enabled chip",
                    TriState::Included,
                    |_, _, _| {},
                )
                .debug_selector(|| "enabled-chip".into()),
            )
            .child(
                tri_state_chip(
                    "disabled-chip",
                    "Disabled",
                    TriState::Included,
                    move |_, _, _| {
                        chip_log.push("chip");
                    },
                )
                .disabled(state.disabled)
                .debug_selector(|| "disabled-chip".into()),
            )
            .child(
                seg_group("choice", "Choice").role(SegRole::Radio).buttons([
                    seg_button("yes", "Yes").active(true),
                    seg_button("none", "Neither")
                        .disabled(state.disabled)
                        .on_click(move |_, _| seg_log.push("seg")),
                ]),
            )
            .child(
                pill_toggle("on", "Enabled toggle", true, |_, _| {})
                    .debug_selector(|| "enabled-toggle".into()),
            )
            .child(
                pill_toggle("off", "Disabled", false, move |_, _| {
                    toggle_log.push("toggle");
                })
                .disabled(state.disabled)
                .debug_selector(|| "disabled-toggle".into()),
            )
            .child(pill_toggle("ro", "Read-only toggle", false, |_, _| {}).read_only(true))
            .into_any_element()
    });
    let log = view.read_with(cx, |view, _| view.state.log.clone());

    let (tree, nodes) = capture(cx);
    assert_no_synthetic_nodes(&tree);

    let enabled_chip = find_node(&nodes, Role::Button, "Enabled chip, included");
    assert!(!enabled_chip.disabled);
    assert_eq!(enabled_chip.toggled, Some(Toggled::True));
    assert_eq!(enabled_chip.children, 0);

    let disabled_chip = find_node(&nodes, Role::Button, "Disabled, included");
    assert!(disabled_chip.disabled);
    assert_eq!(disabled_chip.toggled, Some(Toggled::True));
    assert_eq!(disabled_chip.children, 0);

    let yes_radio = find_node(&nodes, Role::RadioButton, "Yes");
    assert!(!yes_radio.disabled);
    assert_eq!(yes_radio.toggled, Some(Toggled::True));

    let neither_radio = find_node(&nodes, Role::RadioButton, "Neither");
    assert!(neither_radio.disabled);
    assert_eq!(neither_radio.toggled, Some(Toggled::False));
    assert_eq!(neither_radio.children, 0);

    let enabled_toggle = find_node(&nodes, Role::Switch, "Enabled toggle");
    assert!(!enabled_toggle.disabled);
    assert_eq!(enabled_toggle.toggled, Some(Toggled::True));

    let disabled_toggle = find_node(&nodes, Role::Switch, "Disabled");
    assert!(disabled_toggle.disabled);
    assert_eq!(disabled_toggle.toggled, Some(Toggled::False));
    assert_eq!(disabled_toggle.children, 0);

    let ro_toggle = find_node(&nodes, Role::Switch, "Read-only toggle");
    assert!(!ro_toggle.disabled);

    // Disabled controls reject pointer activation and radio arrow navigation.
    click(cx, "disabled-chip");
    click(cx, "disabled-toggle");
    focus_next(cx); // enabled-chip
    focus_next(cx); // radio group ("Yes")
    press(cx, "right");
    assert!(log.take().is_empty());

    // Live transition: disabled -> enabled updates the real nodes and restores activation.
    view.update(cx, |view, cx| {
        view.state.disabled = false;
        cx.notify();
    });
    let (tree, nodes) = capture(cx);
    assert_no_synthetic_nodes(&tree);
    assert!(!find_node(&nodes, Role::Button, "Disabled, included").disabled);
    assert!(!find_node(&nodes, Role::RadioButton, "Neither").disabled);
    assert!(!find_node(&nodes, Role::Switch, "Disabled").disabled);

    press(cx, "right");
    click(cx, "disabled-chip");
    click(cx, "disabled-toggle");
    assert_eq!(log.take(), ["seg", "chip", "toggle"]);

    // Live transition back: enabled -> disabled.
    view.update(cx, |view, cx| {
        view.state.disabled = true;
        cx.notify();
    });
    let (_, nodes) = capture(cx);
    assert!(find_node(&nodes, Role::Button, "Disabled, included").disabled);
    assert!(find_node(&nodes, Role::RadioButton, "Neither").disabled);
    assert!(find_node(&nodes, Role::Switch, "Disabled").disabled);
}

#[gpui::test]
fn flyout_picker_and_row_controls_expose_disabled_state(cx: &mut TestAppContext) {
    struct State {
        disabled: bool,
        date_open: bool,
    }
    let state = State {
        disabled: true,
        date_open: false,
    };
    let (view, ref mut cx) = open(cx, state, |state, _, _| {
        let chips = vec![ChipOption::new("alpha", "Alpha")];
        let options = vec![
            SelectOption::new("day", "Day"),
            SelectOption::new("moc", "Market on close").disabled(true),
        ];
        let today = CalendarDate::parse("2026-06-01").unwrap();
        let dates = vec![
            Expiration::new("2026-06-19"),
            Expiration::new("2026-07-17").state(ExpirationState::Disabled),
        ];
        let spec = NumberSpec {
            min: 0.,
            max: 10.,
            step: 1.,
            ..NumberSpec::default()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                chip_flyout(
                    "chips",
                    "Tags",
                    TriStateSelection::default(),
                    chips,
                    |_, _, _| {},
                )
                .disabled(state.disabled),
            )
            .child(
                select_flyout(
                    "tif",
                    "Order type",
                    Some("day".into()),
                    options,
                    |_, _, _| {},
                )
                .disabled(state.disabled),
            )
            .child(
                date_picker(
                    "exp",
                    "Expiry",
                    Some("2026-06-19".into()),
                    dates,
                    today,
                    |_, _, _| {},
                )
                .disabled(state.disabled)
                .open(state.date_open),
            )
            .child(
                number_picker("qty", "Quantity", 0., spec, |_, _, _| {}).disabled(state.disabled),
            )
            .child(
                editable_list_row("row", "Watchlist")
                    .checkbox(true, state.disabled, |_, _, _| {})
                    .on_delete(|_, _| gpui::Task::ready(()))
                    .delete_disabled(state.disabled),
            )
            .into_any_element()
    });

    let (tree, nodes) = capture(cx);
    assert_no_synthetic_nodes(&tree);
    assert!(find_node(&nodes, Role::Button, "Tags").disabled);
    let order_type = find_node(&nodes, Role::ComboBox, "Order type");
    assert!(order_type.disabled);
    assert_eq!(order_type.value.as_deref(), Some("Day"));
    assert!(find_node(&nodes, Role::ComboBox, "Expiry").disabled);
    let quantity = find_node(&nodes, Role::SpinButton, "Quantity");
    assert!(quantity.disabled);
    assert_eq!(quantity.value.as_deref(), Some("0"));
    assert!(find_node(&nodes, Role::Button, "Decrease").disabled);
    assert!(find_node(&nodes, Role::Button, "Increase").disabled);
    assert!(find_node(&nodes, Role::Button, "Watchlist").disabled);
    assert!(find_node(&nodes, Role::CheckBox, "Toggle Watchlist").disabled);
    assert!(find_node(&nodes, Role::Button, "Delete Watchlist").disabled);

    // Enable controls and open SelectFlyout via keyboard to check enabled + disabled options.
    view.update(cx, |view, cx| {
        view.state.disabled = false;
        cx.notify();
    });
    let (tree, nodes) = capture(cx);
    assert_no_synthetic_nodes(&tree);
    assert!(!find_node(&nodes, Role::Button, "Tags").disabled);
    let order_type = find_node(&nodes, Role::ComboBox, "Order type");
    assert!(!order_type.disabled);
    assert_eq!(order_type.value.as_deref(), Some("Day"));
    assert!(!find_node(&nodes, Role::ComboBox, "Expiry").disabled);
    let quantity = find_node(&nodes, Role::SpinButton, "Quantity");
    assert!(!quantity.disabled);
    assert_eq!(quantity.value.as_deref(), Some("0"));
    // At min bound (0.0), Decrease remains disabled while Increase becomes enabled.
    assert!(find_node(&nodes, Role::Button, "Decrease").disabled);
    assert!(!find_node(&nodes, Role::Button, "Increase").disabled);
    assert!(!find_node(&nodes, Role::Button, "Watchlist").disabled);
    assert!(!find_node(&nodes, Role::CheckBox, "Toggle Watchlist").disabled);
    assert!(!find_node(&nodes, Role::Button, "Delete Watchlist").disabled);

    focus_next(cx); // chip_flyout
    focus_next(cx); // select_flyout
    press(cx, "enter");
    let (_, nodes) = capture(cx);
    assert!(!find_node(&nodes, Role::ListBoxOption, "Day").disabled);
    assert!(find_node(&nodes, Role::ListBoxOption, "Market on close").disabled);

    press(cx, "escape");
    view.update(cx, |view, cx| {
        view.state.date_open = true;
        cx.notify();
    });
    let (_, nodes) = capture(cx);
    let enabled_date = nodes
        .iter()
        .find(|n| {
            n.role == Role::ListBoxOption
                && n.label.as_deref().is_some_and(|l| l.contains("Jun 19"))
        })
        .expect("enabled date option");
    let disabled_date = nodes
        .iter()
        .find(|n| {
            n.role == Role::ListBoxOption
                && n.label.as_deref().is_some_and(|l| l.contains("Jul 17"))
        })
        .expect("disabled date option");
    assert!(!enabled_date.disabled);
    assert!(disabled_date.disabled);
}

#[gpui::test]
fn text_input_exposes_disabled_state_and_live_changes(cx: &mut TestAppContext) {
    let input: Entity<TextInput> = cx.new(|cx| {
        let mut input = TextInput::new("", cx);
        input.set_aria_label("Symbol".into(), cx);
        input
    });
    let (_view, ref mut cx) = open(cx, input.clone(), |input, _, _| {
        input.clone().into_any_element()
    });

    let (tree, nodes) = capture(cx);
    assert_no_synthetic_nodes(&tree);
    assert!(!find_node(&nodes, Role::TextInput, "Symbol").disabled);

    cx.update(|window, cx| {
        input.update(cx, |input, cx| input.set_disabled(true, window, cx));
    });
    let (_, nodes) = capture(cx);
    assert!(find_node(&nodes, Role::TextInput, "Symbol").disabled);

    cx.update(|window, cx| {
        input.update(cx, |input, cx| input.set_disabled(false, window, cx));
    });
    let (_, nodes) = capture(cx);
    assert!(!find_node(&nodes, Role::TextInput, "Symbol").disabled);
}
