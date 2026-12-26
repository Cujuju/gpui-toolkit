use cujuju_patterns::*;

fn saved(s: Workshop) -> TextMatch {
    TextMatch {
        pattern: "stale".into(),
        spec: None,
        workshop: Some(s),
    }
}
#[test]
fn keywords_and_lists_recompile_with_unicode_edges() {
    assert!(keyword_regex(" ").unwrap().is_none());
    assert_eq!(pattern_name(" /a.b/gi "), "a.b");
    assert_eq!(pattern_name(" sale "), "sale");
    assert_eq!(
        keyword_regex("/sale/gy").unwrap().unwrap().source().flags,
        ""
    );
    assert!(compile_keyword_pattern("/sale/").unwrap().test("SALE"));
    let spec = PatternSpec {
        any_of: vec!["gb".into(), "group buy".into(), "gb".into()],
        all_of: vec!["keyboard".into()],
        none_of: vec!["sold out".into()],
        ..Default::default()
    };
    let value = TextMatch {
        pattern: "old".into(),
        spec: Some(spec.clone()),
        workshop: None,
    };
    assert!(is_pattern_spec(&serde_json::to_value(&spec).unwrap()));
    let mut malformed = serde_json::to_value(&spec).unwrap();
    malformed["noneOf"] = serde_json::json!([1]);
    assert!(!is_pattern_spec(&malformed));
    let p = prepare_text(&value).unwrap();
    assert_eq!(p.re.to_string(), text_pattern(&value).unwrap());
    for text in [
        "GB opens friday for the new Keyboard",
        "keyboard\ngroup    buy",
    ] {
        assert!(p.re.test(text))
    }
    for text in ["gb", "keyboard gb sold  out already", "keyboard 日gb"] {
        assert!(!p.re.test(text))
    }
    let ranges = match_ranges(&p.re, "keyboard gb and another group buy", 1);
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0], 9..11);
    let mut invalid = value;
    invalid.spec = Some(PatternSpec::default());
    assert_eq!(text_pattern_or_empty(&invalid), "");
    invalid.spec.as_mut().unwrap().any_of.push("* ?!".into());
    assert!(
        text_pattern(&invalid)
            .unwrap_err()
            .contains("letter or digit")
    );
}

#[test]
fn selections_preserve_configured_ranges_and_spacing() {
    let base = [block("please tell me more")];
    let mut choice = make_choice(&base, 11..14).unwrap();
    assert_eq!(choice.selected, 1);
    choice.parts[1].words.push("us".into());
    assert_eq!(
        guided_source(&workshop(choice.parts.clone()), false).unwrap(),
        r"please\s+tell\s+(?:me|us)\s+more"
    );
    let plus = replace_text(&choice.parts, "please tell me more for $2.00");
    let mut next = make_choice(&plus, 0..11).unwrap();
    next.parts[0].words.push("send".into());
    let re = workshop_regex(&workshop(next.parts)).unwrap();
    assert!(re.test("send us more for $2.00"));
    assert!(!re.test("send them more for $2.00"));
    let found = detect(&plus).unwrap();
    assert_eq!(found.parts[found.selected].kind, Kind::Price);
    assert_eq!(text_of(&found.parts), text_of(&plus));
    assert!(
        workshop_regex(&workshop(found.parts))
            .unwrap()
            .test("please tell us more for $12.50")
    );
    let parts = split_words(&[block("😀 say (hello 世界) now")]);
    assert!(make_choice(&parts, 1..2).is_none());
    assert!(make_choice(&parts, 6..7).is_none());
    let mut range = make_choice(&parts, 8..16).unwrap();
    assert_eq!(text_of(&range.parts), text_of(&parts));
    range.parts[range.selected].words.push("goodbye".into());
    assert!(
        workshop_regex(&workshop(range.parts))
            .unwrap()
            .test("😀 say (goodbye) now")
    );
}

#[test]
fn structural_operations_and_optional_neighbors() {
    let mut s = preset(0).pattern;
    let parts = &s.parts;
    let grouped = merge(parts, 0).unwrap();
    assert_eq!(
        guided_source(&workshop(grouped.clone()), false),
        guided_source(&s, false)
    );
    assert_eq!(ungroup(&grouped, 0).unwrap(), *parts);
    assert_eq!(
        text_of(&reorder(parts, 1, 0).unwrap()),
        "me please tell more"
    );
    assert_eq!(text_of(&split(parts, 0, 6).unwrap()), text_of(parts));
    assert_eq!(split_words(parts).len(), 4);
    s.scope = Scope::Full;
    s.parts[0].repeat = Some(Repeat::Optional);
    s.parts[1].repeat = Some(Repeat::Optional);
    let re = workshop_regex(&s).unwrap();
    for input in ["more", "us more", "please tell more"] {
        assert!(re.test(input))
    }
    s.parts[2].repeat = Some(Repeat::Optional);
    assert!(workshop_regex(&s).is_err());
    let mut near = preset(3).pattern;
    near.parts[1].link = Some(Link::Either);
    near.exclude = "sold out".into();
    near.require = "now".into();
    let re = workshop_regex(&near).unwrap();
    assert!(re.test("restock Orbit now"));
    for text in [
        "sold out Orbit restock now",
        "Orbit restock now sold out",
        "restock Orbit",
    ] {
        assert!(!re.test(text))
    }
}

#[test]
fn bounds_lookarounds_and_scoped_case() {
    let p = Block {
        repeat: Some(Repeat::Many),
        from: Some(2),
        to: Some(3),
        context: Some(Lookaround::After),
        guard: Some("#".into()),
        ..block("A")
    };
    let mut s = workshop(vec![p]);
    s.flags = "u".into();
    let re = workshop_regex(&s).unwrap();
    assert_eq!(re.exec("#AAA").unwrap().value("match").unwrap(), "AAA");
    for input in ["#aa", "AA", "#A"] {
        assert!(!re.test(input))
    }
    s.parts[0].to = Some(1);
    assert!(workshop_regex(&s).is_err());
    s.parts[0].to = Some(MAX_REPEAT + 1);
    assert!(workshop_regex(&s).is_err());
    for (kind, yes, no) in [
        (Kind::Upper, "Ä", "ä"),
        (Kind::Lower, "δ", "Δ"),
        (Kind::Chars, "A", "a"),
    ] {
        let re = workshop_regex(&workshop(vec![Block {
            kind,
            value: Some("A-Z".into()),
            ..block("A")
        }]))
        .unwrap();
        assert!(re.test(yes), "{kind:?}");
        assert!(!re.test(no), "{kind:?}");
    }
}
#[test]
fn invalid_rules_never_prepare() {
    let mut s = preset(4).pattern;
    s.parts[0].cap = None;
    assert!(workshop_regex(&s).unwrap_err().contains("previously named"));
    for cap in ["match", "cpBlock0", "4name", "bad?"] {
        s.parts[0].cap = Some(cap.into());
        assert!(workshop_regex(&s).is_err())
    }
    s = preset(0).pattern;
    s.parts[1].words.clear();
    assert!(workshop_regex(&s).is_err());
    s.parts[1].kind = Kind::Group;
    assert!(workshop_regex(&s).is_err());
    for flags in ["g", "y", "uv", "mm", "k"] {
        s.manual = Some(Manual {
            body: "x".into(),
            flags: flags.into(),
        });
        assert!(workshop_regex(&s).is_err())
    }
    s = preset(1).pattern;
    s.field = "missing".into();
    assert!(prepare_text(&saved(s.clone())).is_err());
    s.field.clear();
    s.template = "{missing}".into();
    assert!(prepare_text(&saved(s.clone())).is_err());
    s.template.clear();
    s.filter = Filter::Meaning;
    s.intent = " ".into();
    assert!(prepare_text(&saved(s.clone())).is_err());
    s.filter = Filter::Date;
    s.days = Some(36501);
    assert!(prepare_text(&saved(s.clone())).is_err());
    s.filter = Filter::Fuzzy;
    s.term = "ab cd".into();
    assert!(prepare_text(&saved(s)).is_err());
}
#[test]
fn manual_drafts_custom_examples_and_bounded_undo() {
    let input = TextMatch {
        pattern: "/(/m".into(),
        ..Default::default()
    };
    let mut session = Session::new(&input, None);
    assert_eq!(session.draft().pattern.manual.as_ref().unwrap().body, "(");
    session.change(|s| s.manual.as_mut().unwrap().body = "(ok)".into());
    session.set_manual(false);
    session.update("changed".into());
    session.set_manual(true);
    assert_eq!(
        workshop_regex(&session.draft().pattern)
            .unwrap()
            .to_string(),
        "/(ok)/m"
    );
    session.reload_guided().unwrap();
    assert_eq!(
        workshop_regex(&session.draft().pattern)
            .unwrap()
            .to_string(),
        "/changed/iu"
    );
    session.reset();
    assert!(workshop_regex(&session.draft().pattern).is_err());
    session.load(1);
    session.update("Total $99".into());
    assert_eq!(session.draft().pattern.filter, Filter::Off);
    session.edit_examples(|rows| rows.push(("custom".into(), false)));
    session.update("new".into());
    assert_eq!(session.draft().examples()[1].0, "custom");
    for i in 0..60 {
        session.update(i.to_string())
    }
    for _ in 0..60 {
        session.undo()
    }
    assert_eq!(session.draft().message, "9");
    assert!(!session.can_undo());
}
