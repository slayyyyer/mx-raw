//! Finds what the game's window needs: its own folder, and Godot.
use std::path::{Path, PathBuf};

/// The folder with `game` in it, at or above where the program lies.
pub fn root(from: &Path) -> Option<PathBuf> {
    from.ancestors().find(|p| p.join("game/project.godot").is_file()).map(Path::to_path_buf)
}

/// Godot's program: the one asked for, or one in a folder `godot-...` in the game's folder or beside it.
pub fn godot(root: &Path, asked: Option<PathBuf>) -> Option<PathBuf> {
    if asked.is_some() { return asked.filter(|p| p.is_file()); }
    let list = |p: &Path| {
        let mut all: Vec<PathBuf> = p.read_dir().into_iter().flatten().flatten().map(|e| e.path()).collect();
        all.sort();
        all
    };
    let named = |p: &Path, start: &str| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with(start));
    let fits = |p: &PathBuf| named(p, "godot") && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) && !p.to_string_lossy().to_lowercase().ends_with("_console.exe");
    [Some(root), root.parent()].into_iter().flatten().find_map(|p| {
        // the newest first
        list(p).into_iter().rev().filter(|d| named(d, "godot-") && d.is_dir()).find_map(|d| list(&d).into_iter().rev().find(fits))
    })
}

#[cfg(test)]
#[path = "tests/start.rs"]
mod tests;
