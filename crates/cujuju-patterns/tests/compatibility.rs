use cujuju_patterns::*;
use serde_json::{Value, json};

#[test]
fn pinned_node_oracle() {
    let data: Value = serde_json::from_str(include_str!("oracle.json")).unwrap();
    // Reproduce the oracle's local noon in any host time zone.
    let now = jiff::Timestamp::from_millisecond(data["now"].as_i64().unwrap())
        .unwrap()
        .to_zoned(jiff::tz::TimeZone::UTC)
        .datetime()
        .to_zoned(jiff::tz::TimeZone::system())
        .unwrap()
        .timestamp()
        .as_millisecond();
    for (i, p) in data["presets"].as_array().unwrap().iter().enumerate() {
        let preset = preset_at(i, now);
        assert_eq!(TEMPLATES[i], p["title"]);
        assert_eq!(
            preset.pattern,
            serde_json::from_value(p["pattern"].clone()).unwrap()
        );
        assert_eq!(json!(preset.examples), p["examples"]);
        assert_eq!(json!(preset.panel), p["panel"]);
        assert_eq!(json!(preset.selected), p["selected"]);
    }
    let detected = detect(&[block(
        "☎ foo+1@test.net $99 2026-12-19 12:35 #32 🇨🇦 👩🏽‍💻 <@12345678901234567> 127.0.0.1",
    )])
    .unwrap();
    assert_eq!(json!(detected.parts), data["detected"]["parts"]);
    assert_eq!(json!(detected.selected), data["detected"]["selected"]);
    for case in data["cases"].as_array().unwrap() {
        let raw = case["value"].clone();
        let value: TextMatch = serde_json::from_value(raw.clone()).unwrap();
        let roundtrip = serde_json::to_string(&value).unwrap();
        assert_eq!(
            serde_json::from_str::<TextMatch>(&roundtrip).unwrap(),
            value
        );
        let prepared = prepare_text(&value).unwrap_or_else(|e| panic!("{} {e}", case["regex"]));
        let re = &prepared.re;
        assert_eq!(re.to_string(), case["regex"]);
        assert_eq!(json!(re.captures.names), case["names"]);
        assert_eq!(json!(re.captures.numbers), case["numbers"]);
        assert_eq!(json!(prepared.intent), case["intent"]);
        for expected in case["checks"].as_array().unwrap() {
            let text = expected["text"].as_str().unwrap();
            let check = prepared.check_at(text, now);
            let groups = check.hit.as_ref().map(|m| {
                (0..=m.indices.captures.len())
                    .map(|n| m.group(n))
                    .collect::<Vec<_>>()
            });
            let ranges = match_ranges(re, text, 10)
                .into_iter()
                .map(|r| [r.start, r.end])
                .collect::<Vec<_>>();
            let actual = json!({"text":text,"reason":check.reason,"alert":check.alert,"groups":groups,"ranges":ranges});
            assert_eq!(actual, *expected, "{re} {text:?}");
        }
    }
}
