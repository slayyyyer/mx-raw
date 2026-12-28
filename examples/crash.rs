//! Rides the falls that the game kept again, with the same controls on the same ground, and tells how each came about.
//!
//! `crash [last=5] [from=2] [KEY=VALUE ...]`: so many of them, the newest first, each told from so many seconds before it, with
//! the settings it was ridden with; any other KEY is one of them to change. Up to there every fall is ridden as it was, and from there on
//! with nothing but its controls: where that ends otherwise, something is not as it was.
use glam::*;
use rutline::{bike::*, crash::Crash, files::{self, Files}, home::{usual, Home}, ride::{News, Ride}, track::Track};

fn lean(b: &Bike) -> f64 { f64::atan2(-(b.turn * DVec3::X).y, (b.turn * DVec3::Y).y).to_degrees() }

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str, usual: f64| args.iter().find_map(|a| a.strip_prefix(k)?.strip_prefix('=')?.parse().ok()).unwrap_or(usual);
    let (own, game) = files::installed().expect("MX Simulator is not here");
    let home = Home::open(usual(), Files::open(&own, &game).into());
    let mut c = home.config();
    let all = home.crashes();
    println!("{} falls are kept", all.len());
    let mut track: Option<Track> = None;
    for path in all.iter().rev().take(get("last", 5.0) as usize) {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let f = match std::fs::read(path).map_err(|e| e.to_string()).and_then(|d| Crash::read(&d)) { Ok(f) => f, Err(e) => { println!("{name}: {e}"); continue } };
        let (w, n) = (&f.why, f.steps.len());
        println!("\n{name}, {}, {}: {}\n  knock {:.0} ft/s, {:.0} in one step; {:.0} degrees over the ground; {:.2} s on its side", f.track, f.bike, w.what, w.knock, w.yank, w.over.clamp(-1.0, 1.0).acos().to_degrees(), w.lying);
        if track.as_ref().is_none_or(|t| t.name != f.track) {
            track = Track::load(&home.files, &f.track).map_err(|e| println!("  {e}")).ok();
        }
        let Some(t) = &track else { continue };
        c.set("bike", &f.bike);
        c.set("rider_help", "0"); // where it says nothing there was none yet
        f.settings.iter().for_each(|(k, v)| c.set(k, &v.to_string()));
        args.iter().filter_map(|a| a.split_once('=')).filter(|a| !["last", "from"].contains(&a.0)).for_each(|(k, v)| c.set(k, v));
        let mut r = Ride::new(t, &c);
        (r.wait, r.gate) = (0.0, 0.0);
        f.ruts(&mut r.ground);
        let from = n.saturating_sub((get("from", 2.0) / STEP) as usize);
        println!("  before  speed   lean  height   gas front  rear  stick  body  bars");
        let (mut far, mut fell) = (0.0f64, None);
        for (k, s) in f.steps.iter().enumerate() {
            if k <= from {
                s.put(&mut r.bike);
                r.back_on();
            }
            far = far.max(r.bike.at.distance(s.at()));
            let (b, i) = (&r.bike, s.controls());
            if k >= from && (n - 1 - k) % 16 == 0 {
                println!("  {:5.2}s {:6.0} {:6.0} {:7.1} {:5.2} {:5.2} {:5.2} {:6.2} {:5.2} {:5.1}", (n - 1 - k) as f64 * STEP, b.go.length(), lean(b), b.at.y - r.ground.height(b.at.x, b.at.z), i.throttle, i.front, i.rear, i.steer, i.lean, b.bars.to_degrees());
            }
            r.step(&i);
            if r.news.contains(&News::Down) {
                fell = Some(k);
                break;
            }
        }
        match fell {
            Some(k) if k + 1 == n => println!("  ridden again it falls in the same step, and was never {:.3} ft away", far.max(0.001)),
            Some(k) => println!("  ridden again it falls {:.2} s sooner", (n - 1 - k) as f64 * STEP),
            None => println!("  ridden again it does not fall there; {far:.1} ft away at most"),
        }
    }
}
