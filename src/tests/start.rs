use super::*;

fn folder(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("rutline_start_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn put(p: PathBuf) -> PathBuf {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "").unwrap();
    p
}

#[test]
fn the_games_folder_is_found_from_where_the_program_lies() {
    let p = folder("root");
    put(p.join("own/game/project.godot"));
    assert_eq!(root(&p.join("own/target/release/rutline.exe")), Some(p.join("own")));
    assert_eq!(root(&p.join("other/rutline.exe")), None);
    std::fs::remove_dir_all(p).unwrap();
}

#[test]
fn godot_is_found_beside_the_game_and_not_the_one_with_a_console() {
    let p = folder("godot");
    let own = p.join("own");
    std::fs::create_dir_all(own.join("godot")).unwrap(); // the game's own code, not the program
    assert_eq!(godot(&own, None), None);
    let old = put(p.join("godot-4.7/Godot_v4.7-stable_win64.exe"));
    assert_eq!(godot(&own, None), Some(old));
    let new = put(p.join("godot-4.8/Godot_v4.8-stable_win64.exe"));
    put(p.join("godot-4.8/Godot_v4.8-stable_win64_console.exe"));
    assert_eq!(godot(&own, None), Some(new.clone()));
    let inside = put(own.join("godot-4.8/Godot_v4.8-stable_win64.exe"));
    assert_eq!(godot(&own, None), Some(inside));
    assert_eq!(godot(&own, Some(new.clone())), Some(new));
    assert_eq!(godot(&own, Some(p.join("nothing.exe"))), None, "one asked for by name is not swapped for another");
    std::fs::remove_dir_all(p).unwrap();
}
