//! Starts the game: its window is Godot's, with the project in `game`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use std::process::Command;

use mx_raw::start::{godot, root};
use windows::core::HSTRING;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

const HELP: &str = "mx-raw [--track NAME]
  Opens the game. With --track it goes straight to that track.";

fn start(track: Option<String>) -> Result<(), String> {
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = root(&own).ok_or("The folder \"game\" was not found. Keep this program inside MX Raw's own folder.")?;
    let godot = godot(&root, std::env::var_os("MX_RAW_GODOT").map(Into::into)).ok_or("Godot 4.8 was not found. Unpack it into a folder godot-4.8 beside MX Raw's own.")?;
    if !root.join("target/release/mx_raw_godot.dll").is_file() { return Err("The game has not been built yet: cargo build --release".into()); }
    let run = || { let mut c = Command::new(&godot); c.arg("--path").arg(root.join("game")); c };
    let e = |e: std::io::Error| format!("Godot could not be started: {e}");
    // Godot looks through a project once before it can run it
    let knows = std::fs::read_to_string(root.join("game/.godot/extension_list.cfg")).is_ok_and(|l| l.contains("mx_raw.gdextension"));
    if !knows { run().args(["--headless", "--import"]).status().map_err(e)?; }
    let mut c = run();
    if let Some(t) = track { c.arg("--").arg(t); }
    let done = c.status().map_err(e)?;
    if done.success() { Ok(()) } else { Err("The game stopped with an error.".into()) }
}

fn main() {
    let mut a = std::env::args().skip(1);
    let done = match (a.next().as_deref(), a.next()) {
        (None, _) => start(None),
        (Some("--track"), Some(name)) => start(Some(name)),
        _ => Err(HELP.to_string()),
    };
    if let Err(e) = done {
        unsafe { MessageBoxW(None, &HSTRING::from(e), &HSTRING::from("MX Raw"), MB_OK | MB_ICONERROR) };
        std::process::exit(1);
    }
}
