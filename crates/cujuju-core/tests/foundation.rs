use cujuju_core::{
    editing::Editor,
    settings::{PersistedMap, PersistedSet, Setting},
};
use std::{fs, path::PathBuf};

fn path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cujuju-{}-{name}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    dir.join("setting.json")
}

#[test]
fn settings_distinguish_missing_null_corruption_and_denied_writes() {
    let p = path("setting");
    let default = Some(vec![1, 2]);
    let load = || Setting::load(&p, default.clone());
    let mut s = load();
    assert_eq!(s.get(), &default);
    assert!(
        s.update(|v| v.as_ref().map(|v| vec![v.len() as i32]))
            .unwrap()
    );
    assert_eq!(load().get(), &Some(vec![2]));
    assert!(s.set(None).unwrap());
    assert_eq!(fs::read_to_string(&p).unwrap(), "null");
    assert_eq!(load().get(), &None);
    assert!(s.remove(default.clone()));
    assert_eq!(load().get(), &default);
    fs::write(&p, b"not json").unwrap();
    assert_eq!(load().get(), &default);
    let mut denied = Setting::load(p.join("child"), 1);
    assert!(!denied.set(2).unwrap());
    assert_eq!(*denied.get(), 2);
    fs::remove_file(&p).unwrap();
    fs::remove_dir(p.parent().unwrap()).unwrap();
}

#[test]
fn collections_preserve_order_and_wire_formats() {
    let p = path("collections");
    let load = || PersistedMap::<u32, bool>::load(&p);
    let mut map = load();
    assert!(map.entries().is_empty());
    map.set(5, true);
    map.set(3, true);
    let before = map.entries().to_owned();
    map.set(5, false);
    assert_eq!(before, [(5, true), (3, true)]);
    assert_eq!(
        fs::read_to_string(&p).unwrap(),
        r#"[["5","false"],["3","true"]]"#
    );
    assert_eq!(load().get(&5), Some(&false));
    map.remove(&5);
    assert!(!load().has(&5));
    map.clear();
    assert!(load().entries().is_empty());
    let load = || PersistedSet::<u32>::load(&p);
    let mut set = load();
    set.add(7);
    set.add(7);
    set.toggle(2);
    assert_eq!(fs::read_to_string(&p).unwrap(), r#"["7","2"]"#);
    set.toggle(7);
    set.remove(&7);
    assert_eq!(load().values(), [2]);
    set.clear();
    assert_eq!(fs::read_to_string(&p).unwrap(), "[]");
    fs::write(&p, r#"["1","bad"]"#).unwrap();
    assert!(load().values().is_empty());
    fs::remove_file(&p).unwrap();
    fs::remove_dir(p.parent().unwrap()).unwrap();
}

#[test]
fn grapheme_selection_reversal_and_history() {
    let mut e = Editor::new("a👩🏽‍💻e\u{301}");
    e.step(false, true);
    assert_eq!(&e.text()[e.selection()], "e\u{301}");
    assert!(e.reversed());
    e.step(false, false);
    e.delete(false);
    assert_eq!(e.text(), "ae\u{301}");
    e.undo();
    assert!(e.text().contains("👩🏽‍💻"));
    e.redo();
    e.undo();
    e.replace(None, "x\r\ny", false, None);
    e.redo();
    assert_eq!(e.text(), "a👩🏽‍💻x ye\u{301}");
    e.select_word(0);
    assert_eq!(e.selection(), 0..1);
    e.move_to(0, false);
    e.delete(true);
    assert!(e.text().starts_with('👩'));
}

#[test]
fn ime_reconversion_undo_restores_original_selection() {
    let mut e = Editor::new("ok");
    e.select(0..2);
    e.replace(None, "ok", true, None);
    e.replace(None, "OK", false, None);
    e.undo();
    assert_eq!(e.text(), "ok");
    assert_eq!(e.selection(), 0..2);
}
