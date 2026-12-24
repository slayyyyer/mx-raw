//! Rides MX Simulator tracks.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

const HELP: &str = "rutline [--track NAME]
  Opens the game. With --track it goes straight to that track.";

fn main() {
    let mut a = std::env::args().skip(1);
    let done = match (a.next().as_deref(), a.next()) {
        (None, _) => rutline::app::run(None),
        (Some("--track"), Some(name)) => rutline::app::run(Some(name)),
        _ => Err(HELP.to_string()),
    };
    if let Err(e) = done {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
