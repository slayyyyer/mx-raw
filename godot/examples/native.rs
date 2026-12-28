//! The same ride as the game's `check=SECONDS`, without Godot: `native TRACK SECONDS`.
#[path = "../src/auto.rs"]
#[allow(dead_code)]
mod auto;
use rutline::{files, home::{usual, Home}, play::Play, ride::Ride, track::Track};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (own, game) = files::installed().unwrap();
    let home = Home::open(usual(), files::Files::open(&own, &game).into());
    let (t, c) = (Track::load(&home.files, &a[1]).unwrap(), home.config());
    println!("{}", auto::check(&mut Play::new(Ride::new(&t, &c)), a[2].parse().unwrap()));
}
