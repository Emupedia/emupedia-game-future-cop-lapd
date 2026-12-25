//! The browser build's file list (`host::tree`).

use fcop::host::tree::Tree;

#[test]
fn paths_match_without_case_and_keep_their_own() {
    let mut t = Tree::new();
    t.add_file("FCopLAPD/Missions/M2C", 5);
    let e = t.get("fcoplapd/missions/m2c").unwrap();
    assert_eq!((e.path, e.size, e.dir), ("FCopLAPD/Missions/M2C", 5, false));
    assert!(t.get("FCopLAPD/missions").unwrap().dir);
    assert!(t.get("FCopLAPD/missions/m3").is_none());
    assert!(t.get("").unwrap().dir);
}

#[test]
fn a_folder_lists_its_names_sorted() {
    let mut t = Tree::new();
    t.add_file("a/c", 1);
    t.add_file("a/B/d", 1);
    assert_eq!(t.names("A").unwrap(), ["B", "c"]);
    assert_eq!(t.names("").unwrap(), ["a"]);
    assert!(t.names("a/c").is_none());
    assert!(t.remove("A/C"));
    assert!(!t.remove("A/C"));
    assert_eq!(t.names("a").unwrap(), ["B"]);
}

#[test]
fn a_file_added_again_has_the_new_size_and_its_first_name() {
    let mut t = Tree::new();
    t.add_file("Saves/Game.cfg", 3);
    t.add_file("saves/game.CFG", 9);
    let e = t.get("SAVES/GAME.CFG").unwrap();
    assert_eq!((e.path, e.size), ("Saves/Game.cfg", 9));
}
