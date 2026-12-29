use super::*;

#[test]
fn css_and_draft_syntax() {
    for input in ["#f008", "#ff000088", "RGBA(300, 0, 0, .53333336)"] {
        assert_eq!(parse_color(input), parse_color("#ff000088"));
    }
    assert_eq!(extract_alpha("rgb(1 2 3 / 40%)"), 40);
    assert_eq!(extract_base_hex("rgba(1.6, 0, 260, 5)"), "#0200ff");
    assert_eq!(apply_alpha("abc", 50.), "#aabbcc80");
    assert_eq!(apply_alpha("#1234", 120.), "#112233");
    for bad in [
        "#12",
        "red",
        "rgb(1 2 3 4)",
        "rgb(1 2 .)",
        "rgb(1 2 3 / 1.2.3)",
    ] {
        assert_eq!(parse_color(bad), None);
    }
    assert_eq!(parse_rgb_input("1, 2 255"), Some(Rgb::from_hex(0x0102ff)));
    for bad in ["0 2", "1 2 256", "0 1 2.5", "-1 2 3"] {
        assert_eq!(parse_rgb_input(bad), None)
    }
}

#[test]
fn palette_and_hue_boundaries() {
    for r in 0..=u8::MAX {
        let rgb = Rgb {
            r,
            g: u8::MAX - r,
            b: r.wrapping_mul(7),
        };
        assert_eq!(hsv_to_rgb(rgb_to_hsv(rgb)), rgb);
    }
    assert_eq!(TV_PALETTE_MAIN.len(), 7 * COLUMNS);
    for rgb in TV_PALETTE_ROW1.into_iter().chain(TV_PALETTE_MAIN) {
        assert_eq!(hsv_to_rgb(rgb_to_hsv(rgb)), rgb);
        assert_eq!(hex_to_hsv(&rgb_to_hex(rgb)), Some(rgb_to_hsv(rgb)));
    }
    let red = Hsv {
        h: TURN,
        s: PERCENT,
        v: PERCENT,
    };
    assert_eq!(hsv_to_hex(red), "#ff0000");
    assert_eq!(carry_hsv(Hsv::default(), red), Hsv { v: 0., ..red });
    assert_eq!(carry_hsv(hex_to_hsv("aaa").unwrap(), red).h, TURN);
}

#[test]
fn nested_cancel_preserves_original_spelling_and_saved_edits() {
    let original = "rgba(1, 2, 3, .5)";
    let mut picker = PickerState::new(original);
    let red = Rgb::from_hex(0xff0000);
    picker.select(red);
    picker.open_full();
    picker.select(Rgb::default());
    assert_eq!(picker.previous(), Some(red));
    assert!(!picker.cancel());
    assert_eq!(picker.value(), "#ff000080");
    for _ in 0..2 {
        picker.open_full();
        picker.add()
    }
    assert!(picker.cancel());
    assert_eq!(picker.value(), original);
    assert_eq!(picker.saved(), &[red]);
    picker.delete(red);
    assert!(picker.saved().is_empty());
    picker.set_opacity(0);
    picker.commit();
    picker.set_opacity(100);
    assert!(picker.cancel());
    assert_eq!(picker.value(), "#01020300");
}
